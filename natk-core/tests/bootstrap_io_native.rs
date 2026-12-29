// Native I/O parity tests; actual Natk-written compiler is compiled from the
// checkout's bootstrap sources (not an old cached compiler or Rust wrapper).
use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_artifact_output, execute_with_directory, execute_with_output,
    load_bootstrap_artifact,
};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    sync::{Arc, Mutex, OnceLock, atomic::AtomicBool},
};
const CUSTOM: &str = r#"
pub resource Cap;
#[noncopy] #[try(Good,Bad)] pub enum Open {Bad(u64), Good(Cap)}
#[try(Good,Bad)] pub enum Result {Bad(u64), Good}
#[host(stdout_open)] extern fn get()->Open;
pub fn acquire()->Open { return get(); }
fn portion(offset:u64,total:u64)->u64 {
    if offset>=5 {return 0;} if offset>=4{return 1;} return 2;
}
#[host(stdout_transfer,portion)] extern async fn transfer(out:Cap,text:str16)->Result;
pub async fn send(text:str16,out:Cap)->Result {return await transfer(out,text);}
"#;
const CUSTOM_ROOT: &str = r#"use custom::Result;use custom::acquire;use custom::send;async fn main()->Result{let cap=acquire()?;return await send("abcdefghi",cap);}"#;
const HELLO: &str = include_str!("../../examples/codes/hello-world.nk");
const FILE: &str = include_str!("../../examples/codes/hello-file.nk");
fn native_compiler() -> &'static Artifact {
    static COMPILER: OnceLock<Artifact> = OnceLock::new();
    COMPILER.get_or_init(build_native_compiler)
}
fn build_native_compiler() -> Artifact {
    // The explicit self-hosted test compiler never falls back to Stage0.
    if let Some(path) = std::env::var_os("NATK_IO_NATIVE_TEST_COMPILER") {
        let bytes = fs::read(path).expect("explicit native I/O test compiler");
        eprintln!("Actual explicit native I/O compiler bytes: {}", bytes.len());
        return load_bootstrap_artifact(bytes).expect("verified native I/O test compiler");
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut sources: Vec<_> = fs::read_dir(root.join("bootstrap"))
        .unwrap()
        .filter_map(|p| {
            let p = p.unwrap().path();
            (p.extension().and_then(|x| x.to_str()) == Some("nk")).then(|| {
                (
                    format!("bootstrap::{}", p.file_stem().unwrap().to_str().unwrap()),
                    fs::read_to_string(&p).unwrap(),
                )
            })
        })
        .collect();
    sources.sort_by(|a, b| a.0.cmp(&b.0));
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend(
        sources
            .iter()
            .map(|(path, source)| SourceModule { path, source }),
    );
    compile_with_modules(
        include_str!("../../examples/codes/bootstrap-compile-bundle.nk"),
        &registry,
    )
    .unwrap()
}
fn pack(root: &str, modules: &[SourceModule<'_>], target: &str) -> Vec<u8> {
    let mut out = format!("{target}\n{}\n{}\n@\n", root.len(), root);
    let mut list = modules.to_vec();
    list.sort_by(|a, b| a.path.cmp(b.path));
    for m in list {
        out.push_str(&format!(
            "{}\n{}\n{}\n@\n",
            m.path,
            m.source.len(),
            m.source
        ));
    }
    out.into_bytes()
}
fn stdio_modules(file: bool) -> Vec<SourceModule<'static>> {
    STANDARD_MODULES
        .iter()
        .copied()
        .filter(|m| {
            matches!(
                m.path,
                "core::result"
                    | "std::io"
                    | "std::io::stdio"
                    | "std::io::writer"
                    | "std::io::error"
                    | "std::io::buffer"
            ) || (file && m.path == "std::fs")
        })
        .collect()
}
fn compile_native(
    compiler: &Artifact,
    source: &str,
    modules: &[SourceModule<'_>],
) -> (Value, Option<Vec<u8>>) {
    compile_native_target(compiler, source, modules, "")
}
fn compile_native_target(
    compiler: &Artifact,
    source: &str,
    modules: &[SourceModule<'_>],
    target: &str,
) -> (Value, Option<Vec<u8>>) {
    let input = pack(source, modules, target);
    let budget = input.len() * 32 + 32768;
    let (status, publication) =
        execute_with_artifact_output(compiler, 2_000_000_000, Some(input), budget).unwrap();
    (status, publication.map(|p| p.into_bytes()))
}
fn native_artifact(compiler: &Artifact, source: &str, modules: &[SourceModule<'_>]) -> Artifact {
    let (status, publication) = compile_native(compiler, source, modules);
    assert_eq!(
        status,
        Value::U64(0),
        "native compilation failed for {source}"
    );
    let bytes = publication.expect("no actual native compiler publication");
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    load_bootstrap_artifact(bytes).unwrap()
}
#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);
impl Write for Sink {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let n = data.len().min(2);
        self.0.lock().unwrap().extend_from_slice(&data[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
#[test]
fn native_ordinary_stdout_and_changed_literal() {
    let compiler = native_compiler();
    for (src, wanted) in [
        (HELLO.to_owned(), b"Hello, world!\n".as_slice()),
        (HELLO.replace("Hello, world!", "Natk"), b"Natk\n".as_slice()),
        (HELLO.replace("Hello, world!", "竹"), "竹\n".as_bytes()),
        (HELLO.replace("Hello, world!\\n", ""), b"".as_slice()),
    ] {
        let art = native_artifact(compiler, &src, &stdio_modules(false));
        let sink = Sink::default();
        let (result, _) = execute_with_output(
            &art,
            100_000,
            Some(Box::new(sink.clone())),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert_eq!(result, Value::Enum { tag: 0, payload: 0 });
        assert_eq!(*sink.0.lock().unwrap(), wanted);
    }
}
#[test]
fn native_ordinary_file_requires_explicit_dir_and_create_new() {
    let compiler = native_compiler();
    let art = native_artifact(compiler, FILE, &stdio_modules(true));
    assert!(natk_core::execute(&art, 100_000).is_err());
    let dir = std::env::temp_dir().join(format!(
        "natk-native-io-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let (r, _) =
        execute_with_directory(&art, 100_000, &dir, Arc::new(AtomicBool::new(false))).unwrap();
    assert_eq!(r, Value::Enum { tag: 0, payload: 0 });
    assert_eq!(
        fs::read(dir.join("output.txt")).unwrap(),
        b"Hello, world!\n"
    );
    let (r, _) =
        execute_with_directory(&art, 100_000, &dir, Arc::new(AtomicBool::new(false))).unwrap();
    assert_eq!(
        r,
        Value::Enum {
            tag: 1,
            payload: 1 << 32
        }
    );
    assert_eq!(
        fs::read(dir.join("output.txt")).unwrap(),
        b"Hello, world!\n"
    );

    let altered = FILE
        .replace("output.txt", "changed.txt")
        .replace("Hello, world!", "Natk");
    let art = native_artifact(compiler, &altered, &stdio_modules(true));
    assert_eq!(
        execute_with_directory(&art, 100_000, &dir, Arc::new(AtomicBool::new(false)))
            .unwrap()
            .0,
        Value::Enum { tag: 0, payload: 0 }
    );
    assert_eq!(fs::read(dir.join("changed.txt")).unwrap(), b"Natk\n");
    fs::remove_file(dir.join("changed.txt")).unwrap();
    for path in ["../x", "/absolute", "nested/file", ".."] {
        let src = FILE.replace("output.txt", path);
        let (status, publication) = compile_native(compiler, &src, &stdio_modules(true));
        assert_ne!(status, Value::U64(0), "{src}");
        assert!(publication.is_none());
    }
    fs::remove_file(dir.join("output.txt")).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn load_actual_stage0_terminal_output_and_reject_mismatched_early_tag() {
    let stage0 = natk_core::compile(HELLO).unwrap();
    let art = load_bootstrap_artifact(stage0.wasm().to_vec()).unwrap();
    let sink = Sink::default();
    assert_eq!(
        execute_with_output(
            &art,
            100_000,
            Some(Box::new(sink.clone())),
            Arc::new(AtomicBool::new(false))
        )
        .unwrap()
        .0,
        Value::Enum { tag: 0, payload: 0 }
    );
    assert_eq!(*sink.0.lock().unwrap(), b"Hello, world!\n");
    let mut bytes = stage0.wasm().to_vec();
    let mut patch = None;
    for p in wasmparser::Parser::new(0).parse_all(&bytes) {
        if let wasmparser::Payload::CodeSectionEntry(body) = p.unwrap() {
            let mut ops = body.get_operators_reader().unwrap();
            while !ops.eof() {
                let at = ops.original_position();
                if matches!(
                    ops.read().unwrap(),
                    wasmparser::Operator::I64Const { value: 1 }
                ) {
                    patch = Some(at + 1);
                    break;
                }
            }
            break;
        }
    }
    bytes[patch.expect("actual early error tag")] = 0;
    assert!(load_bootstrap_artifact(bytes).is_err());
}

#[test]
fn native_custom_source_policy_and_ownership_rejection() {
    // Names, order, and the transfer policy deliberately differ from the std
    // library. A guessed library spelling or canned hello output cannot pass.
    let compiler = native_compiler();
    let source = CUSTOM_ROOT;
    let registry = [SourceModule {
        path: "custom",
        source: CUSTOM,
    }];
    let art = native_artifact(compiler, source, &registry);
    let sink = Sink::default();
    let result = execute_with_output(
        &art,
        100_000,
        Some(Box::new(sink.clone())),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .0;
    assert_eq!(result, Value::Enum { tag: 1, payload: 0 });
    assert_eq!(*sink.0.lock().unwrap(), b"abcde");
    let invalid = CUSTOM.replace("return 2;", "return total+1;");
    let art = native_artifact(
        compiler,
        source,
        &[SourceModule {
            path: "custom",
            source: &invalid,
        }],
    );
    let sink = Sink::default();
    let result = execute_with_output(
        &art,
        100_000,
        Some(Box::new(sink.clone())),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap()
    .0;
    assert_eq!(
        result,
        Value::Enum {
            tag: 0,
            payload: 6 << 32
        }
    );
    assert!(sink.0.lock().unwrap().is_empty());
    for source in [
        source.replace("return await", "return"),
        source.replace("acquire()?", "acquire()"),
        source.replace("return await", "let duplicate=cap;return await"),
        source.replace(
            "return await send(\"abcdefghi\",cap);",
            "return Result::Good;",
        ),
    ] {
        let (status, publication) = compile_native(compiler, &source, &registry);
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(publication.is_none(), "{source}");
    }
}

fn p1(compiler: &Artifact, source: &str, modules: &[SourceModule<'_>]) -> Vec<u8> {
    let (status, publication) = compile_native_target(compiler, source, modules, "@wasi-p1");
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = publication.expect("native P1 publication");
    natk_core::verify_wasi_p1(&bytes).unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    bytes
}
#[test]
fn native_p1_explicit_target_verifies_actual_binary() {
    let compiler = native_compiler();
    let core = native_artifact(compiler, HELLO, &stdio_modules(false));
    let stdout = p1(compiler, HELLO, &stdio_modules(false));
    let file = p1(compiler, FILE, &stdio_modules(true));
    assert_ne!(core.wasm(), stdout);
    assert_ne!(stdout, file);
    assert!(load_bootstrap_artifact(stdout).is_err());
    for (source, target) in [
        ("fn main()->u64{42}", "@wasi-p1"),
        (HELLO, "@unknown"),
        (HELLO, "wasi-p1"),
    ] {
        let (status, publication) =
            compile_native_target(compiler, source, &stdio_modules(false), target);
        assert_ne!(status, Value::U64(0), "{source} {target}");
        assert!(publication.is_none());
    }
    for pure in [
        "fn main()->u64{42}",
        "#[require(no_alloc)]fn main()->u64{42}",
        "fn main()->u64{#[require(branch)]return 42;}",
    ] {
        let (status, publication) = compile_native_target(compiler, pure, &[], "@wasi-p1");
        assert_ne!(status, Value::U64(0), "{pure}");
        assert!(publication.is_none());
    }
    let invalid = FILE.replace("output.txt", "../x");
    let (status, publication) =
        compile_native_target(compiler, &invalid, &stdio_modules(true), "@wasi-p1");
    assert_ne!(status, Value::U64(0));
    assert!(publication.is_none());
}
#[test]
#[ignore = "requires installed Wasmtime CLI"]
fn native_p1_runs_source_defined_stdout_file_and_policy() {
    use std::process::Command;
    let compiler = native_compiler();
    let dir = std::env::temp_dir().join(format!(
        "natk-native-p1-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let program = dir.join("program.wasm");
    let allowed = dir.join("allowed");
    fs::create_dir(&allowed).unwrap();
    let run = |bytes: &[u8], authorize: bool| {
        fs::write(&program, bytes).unwrap();
        let mut command = Command::new("wasmtime");
        command.arg("run");
        if authorize {
            command
                .arg("--dir")
                .arg(format!("{}::.", allowed.display()));
        }
        command.arg(&program).output().unwrap()
    };
    for (src, wanted) in [
        (HELLO.to_owned(), b"Hello, world!\n".as_slice()),
        (HELLO.replace("Hello, world!", "竹"), "竹\n".as_bytes()),
        (HELLO.replace("Hello, world!\\n", ""), b"".as_slice()),
    ] {
        let result = run(&p1(compiler, &src, &stdio_modules(false)), false);
        assert!(result.status.success(), "{result:?}");
        assert_eq!(result.stdout, wanted);
    }
    let bytes = p1(compiler, FILE, &stdio_modules(true));
    assert!(!run(&bytes, false).status.success());
    assert!(!allowed.join("output.txt").exists());
    let result = run(&bytes, true);
    assert!(result.status.success(), "{result:?}");
    assert_eq!(
        fs::read(allowed.join("output.txt")).unwrap(),
        b"Hello, world!\n"
    );
    assert!(!run(&bytes, true).status.success());
    assert_eq!(
        fs::read(allowed.join("output.txt")).unwrap(),
        b"Hello, world!\n"
    );
    let changed = FILE
        .replace("output.txt", "changed.txt")
        .replace("Hello, world!", "Natk");
    assert!(
        run(&p1(compiler, &changed, &stdio_modules(true)), true)
            .status
            .success()
    );
    assert_eq!(fs::read(allowed.join("changed.txt")).unwrap(), b"Natk\n");
    for (policy, expected, success) in [
        (CUSTOM.to_owned(), b"abcde".as_slice(), true),
        (
            CUSTOM.replace("return 2;", "return total+1;"),
            b"".as_slice(),
            false,
        ),
    ] {
        let bytes = p1(
            compiler,
            CUSTOM_ROOT,
            &[SourceModule {
                path: "custom",
                source: &policy,
            }],
        );
        let result = run(&bytes, false);
        assert_eq!(result.status.success(), success, "{result:?}");
        assert_eq!(result.stdout, expected);
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn native_p1_final_adapter_verifier_rejects_tampered_valid_wasm() {
    check_native_adapter(
        p1(native_compiler(), HELLO, &stdio_modules(false)),
        "p1",
        b"fd_write",
    );
}
fn check_native_adapter(bytes: Vec<u8>, variant: &str, import_name: &[u8]) {
    use natk_core::execute_with_input_and_storage;
    // Build the independent native read-only verifier from the actual
    // generated adapter source, and feed it final bytes via explicit backing.
    let lo = u64::from_le_bytes(*b"Hello, w");
    let mut high = [0u8; 8];
    high[..6].copy_from_slice(b"orld!\n");
    let hi = u64::from_le_bytes(high);
    let driver = format!(
        r#"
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
use bootstrap::wasi_adapter_p1::p1_stdout_verify;
fn settle(p:Provider)->u64{{match finish(p){{Closing::Closed=>{{return 0;}},Closing::Busy(p)=>{{return settle(p);}},}}}}
fn fill(s:&Input,b:&mut Block)->bool{{
    let len:u64=length(&s);let mut i:u64=0;
    while i<len{{let v:u64=byte(&s,i);match push(&mut b,v){{Status::Ok=>{{}},Status::Err(e)=>{{return false;}},}}i=i+1;}}
    return p1_stdout_verify(&b,14,{lo},{hi},0,1);
}}
fn verify(s:&Input,p:&Provider)->u64{{let len:u64=length(&s);match allocate(&p,len){{BlockResult::Ok(b)=>{{let mut x:Block=b;let ok:bool=fill(&s,&mut x);close(x);if ok{{return 1;}}return 0;}},BlockResult::Err(e)=>{{return 990+e;}},}}}}
fn run_input(s:&Input)->u64{{match open(){{ProviderResult::Ok(p)=>{{let result:u64=verify(&s,&p);return result+settle(p);}},ProviderResult::Err(e)=>{{return 980+e;}},}}}}
fn main()->u64{{match acquire(){{Open::Ok(s)=>{{let result:u64=run_input(&s);release(s);return result;}},Open::Err(e)=>{{return 970+e;}},}}}}
"#
    );
    let driver = if variant == "p1" {
        driver
    } else {
        driver
            .replace(
                "bootstrap::wasi_adapter_p1",
                "bootstrap::wasi_adapter_component",
            )
            .replace("p1_stdout_verify", &format!("{variant}_stdout_verify"))
    };
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend([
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
            path: "bootstrap::artifact_verify",
            source: include_str!("../../bootstrap/artifact_verify.nk"),
        },
        SourceModule {
            path: "bootstrap::wasm_writer",
            source: include_str!("../../bootstrap/wasm_writer.nk"),
        },
    ]);
    let verifier = compile_with_modules(&driver, &registry).unwrap();
    let check = |bytes: Vec<u8>| {
        let len = bytes.len();
        execute_with_input_and_storage(&verifier, 20_000_000, bytes, len + 1).unwrap()
    };
    assert_eq!(check(bytes.clone()), Value::U64(1));
    for (needle, replacement) in [(b"Hello, world!\n".as_slice(), b'J'), (import_name, b'g')] {
        let mut tampered = bytes.clone();
        let at = tampered
            .windows(needle.len())
            .position(|s| s == needle)
            .unwrap();
        tampered[at] = replacement;
        wasmparser::Validator::new()
            .validate_all(&tampered)
            .unwrap();
        assert_eq!(check(tampered), Value::U64(0));
    }
}

fn component_target(
    compiler: &Artifact,
    source: &str,
    modules: &[SourceModule<'_>],
    target: &str,
) -> Vec<u8> {
    let (status, publication) = compile_native_target(compiler, source, modules, target);
    assert_eq!(status, Value::U64(0), "{source} ({target})");
    let bytes = publication.expect("native component publication");
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    match target {
        "@wasi-p2" => natk_core::verify_wasi_p2(&bytes).unwrap(),
        "@wasi-p3" => natk_core::verify_wasi_p3(&bytes).unwrap(),
        _ => panic!("invalid component test target"),
    }
    bytes
}
#[test]
fn native_p2_p3_explicit_targets_verify_actual_components() {
    let compiler = native_compiler();
    for target in ["@wasi-p2", "@wasi-p3"] {
        let stdout = component_target(compiler, HELLO, &stdio_modules(false), target);
        let file = component_target(compiler, FILE, &stdio_modules(true), target);
        assert_ne!(stdout, file);
        assert!(load_bootstrap_artifact(stdout).is_err());
        for src in [
            "fn main()->u64{42}",
            "#[require(no_alloc)]fn main()->u64{42}",
            "fn main()->u64{#[require(branch)]return 42;}",
        ] {
            let (status, publication) = compile_native_target(compiler, src, &[], target);
            assert_ne!(status, Value::U64(0), "{src} {target}");
            assert!(publication.is_none());
        }
        let invalid = FILE.replace("output.txt", "../x");
        let (status, publication) =
            compile_native_target(compiler, &invalid, &stdio_modules(true), target);
        assert_ne!(status, Value::U64(0));
        assert!(publication.is_none());
    }
}
#[test]
#[ignore = "requires installed Wasmtime CLI"]
fn native_p2_p3_run_actual_component_source_defined_stdout_file_and_policy() {
    use std::process::Command;
    let compiler = native_compiler();
    let base = std::env::temp_dir().join(format!(
        "natk-native-component-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&base).unwrap();
    for target in ["@wasi-p2", "@wasi-p3"] {
        let dir = base.join(&target[1..]);
        fs::create_dir(&dir).unwrap();
        let program = dir.join("program.wasm");
        let allowed = dir.join("allowed");
        fs::create_dir(&allowed).unwrap();
        let run = |bytes: &[u8], authorize: bool| {
            fs::write(&program, bytes).unwrap();
            let mut command = Command::new("wasmtime");
            command.arg("run");
            if authorize {
                command
                    .arg("--dir")
                    .arg(format!("{}::.", allowed.display()));
            }
            command.arg(&program).output().unwrap()
        };
        for (src, wanted) in [
            (HELLO.to_owned(), b"Hello, world!\n".as_slice()),
            (HELLO.replace("Hello, world!", "竹"), "竹\n".as_bytes()),
            (HELLO.replace("Hello, world!\\n", ""), b"".as_slice()),
        ] {
            let result = run(
                &component_target(compiler, &src, &stdio_modules(false), target),
                false,
            );
            assert!(result.status.success(), "{result:?} {target}");
            assert_eq!(result.stdout, wanted);
        }
        let bytes = component_target(compiler, FILE, &stdio_modules(true), target);
        assert!(!run(&bytes, false).status.success());
        assert!(!allowed.join("output.txt").exists());
        let result = run(&bytes, true);
        assert!(result.status.success(), "{result:?} {target}");
        assert_eq!(
            fs::read(allowed.join("output.txt")).unwrap(),
            b"Hello, world!\n"
        );
        assert!(!run(&bytes, true).status.success());
        assert_eq!(
            fs::read(allowed.join("output.txt")).unwrap(),
            b"Hello, world!\n"
        );
        let changed = FILE
            .replace("output.txt", "changed.txt")
            .replace("Hello, world!", "Natk");
        assert!(
            run(
                &component_target(compiler, &changed, &stdio_modules(true), target),
                true
            )
            .status
            .success()
        );
        assert_eq!(fs::read(allowed.join("changed.txt")).unwrap(), b"Natk\n");
        for (policy, expected, success) in [
            (CUSTOM.to_owned(), b"abcde".as_slice(), true),
            (
                CUSTOM.replace("return 2;", "return total+1;"),
                b"".as_slice(),
                false,
            ),
        ] {
            let bytes = component_target(
                compiler,
                CUSTOM_ROOT,
                &[SourceModule {
                    path: "custom",
                    source: &policy,
                }],
                target,
            );
            let result = run(&bytes, false);
            assert_eq!(result.status.success(), success, "{result:?} {target}");
            assert_eq!(result.stdout, expected);
        }
        // A compact ordinary source with a comparatively large component
        // runtime proves the explicit adapter reservation is not keyed to
        // standard library source size or an ambient host allocator.
        let custom_file = CUSTOM
            .replace("stdout_open", "file_create")
            .replace("fn get()->Open", "fn get(path:str16)->Open")
            .replace(
                "fn acquire()->Open { return get(); }",
                "fn acquire(path:str16)->Open { return get(path); }",
            );
        let custom_root = CUSTOM_ROOT.replace("acquire()?", "acquire(\"small\")?");
        assert!(
            run(
                &component_target(
                    compiler,
                    &custom_root,
                    &[SourceModule {
                        path: "custom",
                        source: &custom_file
                    }],
                    target
                ),
                true
            )
            .status
            .success()
        );
        assert_eq!(fs::read(allowed.join("small")).unwrap(), b"abcde");
    }
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn native_component_final_verifiers_reject_tampered_valid_wasm() {
    let compiler = native_compiler();
    for (target, variant) in [("@wasi-p2", "p2"), ("@wasi-p3", "p3")] {
        check_native_adapter(
            component_target(compiler, HELLO, &stdio_modules(false), target),
            variant,
            b"wasi:cli/stdout",
        );
    }
}

#[test]
fn native_debug_core_io_retains_actual_policy_ops_and_settles_output() {
    use wasmparser::{Operator, Parser, Payload};
    let compiler = native_compiler();
    let custom = CUSTOM.replace("return 2;", "let b:bool=false&&true;return 1+1;");
    let modules = [SourceModule {
        path: "custom",
        source: &custom,
    }];
    let mut prior_report = None;
    for marker in ["@core-release", "@core-debug"] {
        let (status, publication) = compile_native_target(compiler, CUSTOM_ROOT, &modules, marker);
        assert_eq!(status, Value::U64(0), "{marker}");
        let bytes = publication.unwrap();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        let mut additions = 0;
        let mut calls = Vec::new();
        for payload in Parser::new(0).parse_all(&bytes) {
            match payload.unwrap() {
                Payload::CodeSectionEntry(body) => {
                    for op in body.get_operators_reader().unwrap() {
                        match op.unwrap() {
                            Operator::I64Add => additions += 1,
                            Operator::Call { function_index } => calls.push(function_index),
                            _ => {}
                        }
                    }
                }
                Payload::MemorySection(_)
                | Payload::GlobalSection(_)
                | Payload::TableSection(_)
                | Payload::DataSection(_) => panic!("hidden backing"),
                _ => {}
            }
        }
        assert_eq!(additions > 0, marker == "@core-debug");
        assert_eq!(calls, [0, 1, 2]);
        let art = load_bootstrap_artifact(bytes).unwrap();
        let sink = Sink::default();
        let (result, report) = execute_with_output(
            &art,
            100_000,
            Some(Box::new(sink.clone())),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert_eq!(result, Value::Enum { tag: 1, payload: 0 });
        assert_eq!(*sink.0.lock().unwrap(), b"abcde");
        assert!(report.pending > 0);
        assert_eq!(report.registrations, report.resumes);
        if let Some(old) = prior_report {
            assert_eq!(old, (report.pending, report.registrations, report.resumes));
        }
        prior_report = Some((report.pending, report.registrations, report.resumes));
        for invalid in [
            CUSTOM_ROOT.replace("return await", "let duplicate=cap;return await"),
            CUSTOM_ROOT.replace("return await", "return"),
            CUSTOM_ROOT.replace("async fn main", "#[require(no_suspend)]async fn main"),
            CUSTOM_ROOT.replace(
                "return await send(\"abcdefghi\",cap);",
                "return Result::Good;",
            ),
        ] {
            let (status, publication) = compile_native_target(compiler, &invalid, &modules, marker);
            assert_ne!(status, Value::U64(0), "{invalid}");
            assert!(publication.is_none());
        }
    }
}

#[test]
fn native_debug_core_stdlib_io_preserves_file_authority_and_actual_output() {
    let compiler = native_compiler();
    let dir = std::env::temp_dir().join(format!(
        "natk-native-debug-io-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    for marker in ["@core-release", "@core-debug"] {
        let modules = stdio_modules(true);
        let (s, b) = compile_native_target(compiler, FILE, &modules, marker);
        assert_eq!(s, Value::U64(0));
        let bytes = b.unwrap();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        let art = load_bootstrap_artifact(bytes).unwrap();
        assert!(natk_core::execute(&art, 100_000).is_err());
        assert!(!dir.join("output.txt").exists());
        let (result, report) =
            execute_with_directory(&art, 100_000, &dir, Arc::new(AtomicBool::new(false))).unwrap();
        assert_eq!(result, Value::Enum { tag: 0, payload: 0 });
        assert!(report.pending > 0);
        assert_eq!(report.registrations, report.resumes);
        assert_eq!(
            fs::read(dir.join("output.txt")).unwrap(),
            b"Hello, world!\n"
        );
        let (result, _) =
            execute_with_directory(&art, 100_000, &dir, Arc::new(AtomicBool::new(false))).unwrap();
        assert_eq!(
            result,
            Value::Enum {
                tag: 1,
                payload: 1 << 32
            }
        );
        assert_eq!(
            fs::read(dir.join("output.txt")).unwrap(),
            b"Hello, world!\n"
        );
        fs::remove_file(dir.join("output.txt")).unwrap();
        for invalid in ["../escape", "/absolute", "nested/file"] {
            let (s, b) = compile_native_target(
                compiler,
                &FILE.replace("output.txt", invalid),
                &modules,
                marker,
            );
            assert_ne!(s, Value::U64(0));
            assert!(b.is_none());
        }
        for (source, expected) in [
            (HELLO.to_owned(), b"Hello, world!\n".as_slice()),
            (HELLO.replace("Hello, world!\\n", ""), b"".as_slice()),
        ] {
            let (s, b) = compile_native_target(compiler, &source, &stdio_modules(false), marker);
            assert_eq!(s, Value::U64(0));
            let art = load_bootstrap_artifact(b.unwrap()).unwrap();
            let sink = Sink::default();
            let (result, report) = execute_with_output(
                &art,
                100_000,
                Some(Box::new(sink.clone())),
                Arc::new(AtomicBool::new(false)),
            )
            .unwrap();
            assert_eq!(result, Value::Enum { tag: 0, payload: 0 });
            assert_eq!(*sink.0.lock().unwrap(), expected);
            assert_eq!(report.registrations, report.resumes);
            if expected.is_empty() {
                assert_eq!(report.pending, 0);
            }
        }
    }
    fs::remove_dir(dir).unwrap();
}

#[test]
fn native_core_io_actual_root_and_policy_proofs_and_warnings() {
    use natk_core::{DiagnosticRecord, execute_with_artifact_and_diagnostics};
    let compiler = native_compiler();
    let run = |source: &str, modules: &[SourceModule<'_>], marker: &str| {
        let input = pack(source, modules, marker);
        let budget = input.len() * 32 + 32768;
        let (status, publication, diagnostic) = execute_with_artifact_and_diagnostics(
            compiler,
            2_000_000_000,
            Some(input.clone()),
            budget,
        )
        .unwrap();
        let rows = diagnostic
            .map(|d| d.rows().collect::<Vec<_>>())
            .unwrap_or_default();
        (status, publication.map(|p| p.into_bytes()), rows, input)
    };
    let row = |input: &[u8], attr: &str, property, status| {
        let offset = input
            .windows(attr.len())
            .position(|r| r == attr.as_bytes())
            .unwrap();
        DiagnosticRecord {
            property,
            status,
            start: offset as u64,
            end: (offset + attr.len()) as u64,
        }
    };
    for marker in [
        "@core-release",
        "@core-debug",
        "@wasi-p1",
        "@wasi-p2",
        "@wasi-p3",
    ] {
        let expect = "#[expect(no_suspend,no_alloc)]";
        let source = CUSTOM_ROOT.replace("async fn main", &format!("{expect}async fn main"));
        let modules = [SourceModule {
            path: "custom",
            source: CUSTOM,
        }];
        let (status, bytes, rows, input) = run(&source, &modules, marker);
        assert_eq!(status, Value::U64(0), "{marker}");
        let core = marker.starts_with("@core");
        assert_eq!(
            rows,
            vec![
                row(&input, expect, 4, 107),
                row(&input, expect, 8, if core { 106 } else { 107 })
            ]
        );
        let bytes = bytes.unwrap();
        let (_, plain) = compile_native_target(compiler, CUSTOM_ROOT, &modules, marker);
        assert_eq!(
            bytes,
            plain.unwrap(),
            "proof attributes must not change artifact"
        );
        if core {
            let art = load_bootstrap_artifact(bytes).unwrap();
            let sink = Sink::default();
            let (v, r) = execute_with_output(
                &art,
                100_000,
                Some(Box::new(sink.clone())),
                Arc::new(AtomicBool::new(false)),
            )
            .unwrap();
            assert_eq!(v, Value::Enum { tag: 1, payload: 0 });
            assert_eq!(*sink.0.lock().unwrap(), b"abcde");
            assert!(r.pending > 0);
        }
        let source = CUSTOM_ROOT.replace("async fn main", "#[require(no_suspend)]async fn main");
        let (status, bytes, rows, _) = run(&source, &modules, marker);
        let wanted = if core { 106 } else { 107 };
        assert!(
            matches!(status,Value::U64(n) if n&1023==wanted),
            "{marker}: {status:?}"
        );
        assert!(bytes.is_none() && rows.is_empty());
        for root in [
            CUSTOM_ROOT.replace("return await", "#[require(no_suspend)]return await"),
            CUSTOM_ROOT.replace("return await", "#[expect(no_suspend)]return await"),
        ] {
            let (s, b, rows, _) = run(&root, &modules, marker);
            assert_ne!(s, Value::U64(0));
            assert!(b.is_none() && rows.is_empty());
        }
    }
    for marker in ["@core-release", "@core-debug"] {
        let empty = HELLO.replace("Hello, world!\\n", "");
        let ready = empty.replace(
            "async fn main",
            "#[require(no_suspend)]#[expect(no_suspend)]async fn main",
        );
        let (s, b, rows, _) = run(&ready, &stdio_modules(false), marker);
        assert_eq!(s, Value::U64(0));
        assert!(rows.is_empty());
        let art = load_bootstrap_artifact(b.unwrap()).unwrap();
        let sink = Sink::default();
        let (_, r) = execute_with_output(
            &art,
            100_000,
            Some(Box::new(sink.clone())),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert_eq!(r.pending, 0);
        assert!(sink.0.lock().unwrap().is_empty());
        let attr = "#[expect(computation,no_suspend)]";
        let policy = CUSTOM
            .replace("fn portion", &format!("{attr}fn portion"))
            .replace(
                "if offset>=5 {return 0;} if offset>=4{return 1;} return 2;",
                "1+1",
            );
        let modules = [SourceModule {
            path: "custom",
            source: &policy,
        }];
        let (s, b, rows, input) = run(CUSTOM_ROOT, &modules, marker);
        assert_eq!(s, Value::U64(0));
        if marker == "@core-debug" {
            assert_eq!(rows, vec![row(&input, attr, 1, 106)]);
        } else {
            assert!(rows.is_empty());
        }
        let art = load_bootstrap_artifact(b.unwrap()).unwrap();
        let sink = Sink::default();
        // Constant request of two eventually exceeds final one byte; both
        // profiles must produce the same real bounded-policy error.
        let (v, _) = execute_with_output(
            &art,
            100_000,
            Some(Box::new(sink.clone())),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert_eq!(
            v,
            Value::Enum {
                tag: 0,
                payload: (6 << 32) | 8
            }
        );
        assert_eq!(*sink.0.lock().unwrap(), b"abcdefgh");
        let hard = policy.replace(attr, "#[require(computation)]#[expect(no_suspend)]");
        let modules = [SourceModule {
            path: "custom",
            source: &hard,
        }];
        let (s, b, rows, _) = run(CUSTOM_ROOT, &modules, marker);
        if marker == "@core-debug" {
            assert!(matches!(s,Value::U64(n) if n&1023==106));
            assert!(b.is_none() && rows.is_empty());
        } else {
            assert_eq!(s, Value::U64(0));
            assert!(b.is_some() && rows.is_empty());
        }
        let unknown_attr = "#[expect(no_suspend)]";
        let helper = CUSTOM.replace("pub fn acquire", &format!("{unknown_attr}pub fn acquire"));
        let modules = [SourceModule {
            path: "custom",
            source: &helper,
        }];
        let (s, b, rows, input) = run(CUSTOM_ROOT, &modules, marker);
        assert_eq!(s, Value::U64(0));
        assert!(b.is_some());
        assert_eq!(rows, vec![row(&input, unknown_attr, 8, 107)]);
        let helper = helper.replace(unknown_attr, "#[require(no_suspend)]");
        let modules = [SourceModule {
            path: "custom",
            source: &helper,
        }];
        let (s, b, rows, _) = run(CUSTOM_ROOT, &modules, marker);
        assert!(matches!(s,Value::U64(n) if n&1023==107));
        assert!(b.is_none() && rows.is_empty());
    }
}

#[test]
fn native_io_and_codrive_authority_registries_cannot_mix() {
    let compiler = native_compiler();
    let mut modules = stdio_modules(false);
    modules.extend(
        STANDARD_MODULES
            .iter()
            .copied()
            .filter(|m| m.path == "std::task::test"),
    );
    modules.push(SourceModule {
        path: "std::task::test_op_async",
        source: include_str!("../../library/std/task/test_op_async.nk"),
    });
    assert_eq!(
        modules
            .iter()
            .filter(|m| m.path.starts_with("std::task::"))
            .count(),
        2
    );
    // Actual distinct authority declarations are explicitly present even
    // though their operation is not invoked by this ordinary I/O root.
    let source = format!("use std::task::test::open;{HELLO}");
    for target in [
        "@core-release",
        "@core-debug",
        "@wasi-p1",
        "@wasi-p1-debug",
        "@wasi-p2",
        "@wasi-p2-debug",
        "@wasi-p3",
        "@wasi-p3-debug",
    ] {
        let (status, publication) = compile_native_target(compiler, &source, &modules, target);
        let Value::U64(code) = status else {
            panic!("invalid status");
        };
        assert_eq!(
            code & 1023,
            155,
            "mixed registry must fail in host signature validation: {target} {code}"
        );
        assert!(publication.is_none());
    }
    // No unrelated authority declaration: exact same supported I/O root
    // remains compilable in both actual Core profile routes.
    for target in ["@core-release", "@core-debug"] {
        let (status, bytes) = compile_native_target(compiler, HELLO, &stdio_modules(false), target);
        assert_eq!(status, Value::U64(0));
        wasmparser::Validator::new()
            .validate_all(&bytes.unwrap())
            .unwrap();
    }
}

fn profiled_wasi_program(file: bool, marker: &str) -> Vec<u8> {
    let source = if file { FILE } else { HELLO };
    let mut modules = stdio_modules(file);
    let policy = modules
        .iter()
        .find(|m| m.path == "std::io::buffer")
        .unwrap()
        .source
        .replace(
            "return total - offset;",
            "let b:bool=false&&true;let unused:u64=1+1;return total - offset;",
        );
    for module in &mut modules {
        if module.path == "std::io::buffer" {
            module.source = &policy;
        }
    }
    let (s, b) = compile_native_target(native_compiler(), source, &modules, marker);
    assert_eq!(s, Value::U64(0), "{marker}");
    let b = b.unwrap();
    if marker.starts_with("@wasi-p1") {
        natk_core::verify_wasi_p1(&b).unwrap();
    } else if marker.starts_with("@wasi-p2") {
        natk_core::verify_wasi_p2(&b).unwrap();
    } else if marker.starts_with("@wasi-p3") {
        natk_core::verify_wasi_p3(&b).unwrap();
    } else {
        panic!("unsupported profiled test marker {marker}");
    }
    wasmparser::Validator::new().validate_all(&b).unwrap();
    b
}

#[test]
fn native_p1_debug_emits_actual_distinct_policy_and_unknown_warnings() {
    use natk_core::execute_with_artifact_and_diagnostics;
    use wasmparser::{Operator, Parser, Payload};
    for file in [false, true] {
        let r = profiled_wasi_program(file, "@wasi-p1");
        let d = profiled_wasi_program(file, "@wasi-p1-debug");
        let mut release_branches = 0;
        for (b, debug) in [(&r, false), (&d, true)] {
            let body = Parser::new(0)
                .parse_all(b)
                .filter_map(|p| match p.unwrap() {
                    Payload::CodeSectionEntry(body) => Some(body),
                    _ => None,
                })
                .nth(1)
                .unwrap();
            let ops = body
                .get_operators_reader()
                .unwrap()
                .into_iter()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(ops.iter().any(|op| matches!(op, Operator::I64Add)), debug);
            let branches = ops
                .iter()
                .filter(|op| matches!(op, Operator::If { .. }))
                .count();
            if debug {
                assert!(branches > release_branches);
            } else {
                release_branches = branches;
            }
            assert!(!ops.iter().any(|op| matches!(op, Operator::Call { .. })));
        }
        assert_ne!(r, d);
    }
    let compiler = native_compiler();
    let modules = stdio_modules(false);
    let source = HELLO.replace("async fn main", "#[expect(no_suspend)]async fn main");
    let input = pack(&source, &modules, "@wasi-p1-debug");
    let budget = input.len() * 32 + 32768;
    let (s, b, rows) =
        execute_with_artifact_and_diagnostics(compiler, 2_000_000_000, Some(input), budget)
            .unwrap();
    assert_eq!(s, Value::U64(0));
    assert!(b.is_some());
    let rows = rows.unwrap().rows().collect::<Vec<_>>();
    assert_eq!((rows[0].property, rows[0].status), (8, 107));
    assert_eq!(rows.len(), 1);
    let source = HELLO.replace("async fn main", "#[require(no_suspend)]async fn main");
    let (s, b) = compile_native_target(compiler, &source, &modules, "@wasi-p1-debug");
    assert!(matches!(s, Value::U64(n) if n&1023==107));
    assert!(b.is_none());
}

fn native_profiled_wasi_real_stdout_file_authority_and_no_overwrite(markers: [&str; 2]) {
    use std::process::Command;
    let dir = std::env::temp_dir().join(format!(
        "natk-wasi-profile-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let program = dir.join("program.wasm");
    let allowed = dir.join("allowed");
    fs::create_dir(&allowed).unwrap();
    for marker in markers {
        fs::write(&program, profiled_wasi_program(false, marker)).unwrap();
        let r = Command::new("wasmtime")
            .args(["run"])
            .arg(&program)
            .output()
            .unwrap();
        assert!(r.status.success(), "{r:?}");
        assert_eq!(r.stdout, b"Hello, world!\n");
        fs::write(&program, profiled_wasi_program(true, marker)).unwrap();
        let r = Command::new("wasmtime")
            .args(["run"])
            .arg(&program)
            .output()
            .unwrap();
        assert!(!r.status.success());
        assert!(!allowed.join("output.txt").exists());
        let run = || {
            Command::new("wasmtime")
                .arg("run")
                .arg("--dir")
                .arg(format!("{}::.", allowed.display()))
                .arg(&program)
                .output()
                .unwrap()
        };
        assert!(run().status.success());
        assert_eq!(
            fs::read(allowed.join("output.txt")).unwrap(),
            b"Hello, world!\n"
        );
        assert!(!run().status.success());
        assert_eq!(
            fs::read(allowed.join("output.txt")).unwrap(),
            b"Hello, world!\n"
        );
        fs::remove_file(allowed.join("output.txt")).unwrap();
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires installed Wasmtime CLI"]
fn native_p1_debug_real_stdout_file_authority_and_no_overwrite() {
    native_profiled_wasi_real_stdout_file_authority_and_no_overwrite([
        "@wasi-p1",
        "@wasi-p1-debug",
    ]);
}
#[test]
#[ignore = "requires installed Wasmtime CLI"]
fn native_p2_debug_real_stdout_file_authority_and_no_overwrite() {
    native_profiled_wasi_real_stdout_file_authority_and_no_overwrite([
        "@wasi-p2",
        "@wasi-p2-debug",
    ]);
}

#[test]
fn native_p2_debug_emits_actual_nested_policy_and_unknown_warnings() {
    use natk_core::execute_with_artifact_and_diagnostics;
    use wasmparser::{Operator, Parser, Payload};
    for file in [false, true] {
        let release = profiled_wasi_program(file, "@wasi-p2");
        let debug = profiled_wasi_program(file, "@wasi-p2-debug");
        let mut release_branches = 0;
        for (bytes, debug) in [(&release, false), (&debug, true)] {
            let modules: Vec<_> = Parser::new(0)
                .parse_all(bytes)
                .filter_map(|p| match p.unwrap() {
                    Payload::ModuleSection {
                        unchecked_range, ..
                    } => Some(&bytes[unchecked_range]),
                    _ => None,
                })
                .collect();
            assert_eq!(modules.len(), 2);
            let bodies: Vec<_> = Parser::new(0)
                .parse_all(modules[1])
                .filter_map(|p| match p.unwrap() {
                    Payload::CodeSectionEntry(body) => Some(body),
                    _ => None,
                })
                .collect();
            assert_eq!(bodies.len(), 6);
            let ops = bodies[2]
                .get_operators_reader()
                .unwrap()
                .into_iter()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(ops.iter().any(|op| matches!(op, Operator::I64Add)), debug);
            let branches = ops
                .iter()
                .filter(|op| matches!(op, Operator::If { .. }))
                .count();
            if debug {
                assert!(branches > release_branches);
            } else {
                release_branches = branches;
            }
            assert!(!ops.iter().any(|op| matches!(op, Operator::Call { .. })));
        }
        assert_ne!(release, debug);
    }
    let compiler = native_compiler();
    let modules = stdio_modules(false);
    let source = HELLO.replace("async fn main", "#[expect(no_suspend)]async fn main");
    let input = pack(&source, &modules, "@wasi-p2-debug");
    let budget = input.len() * 32 + 32768;
    let (s, b, rows) =
        execute_with_artifact_and_diagnostics(compiler, 2_000_000_000, Some(input), budget)
            .unwrap();
    assert_eq!(s, Value::U64(0));
    let bytes = b.unwrap().into_bytes();
    natk_core::verify_wasi_p2(&bytes).unwrap();
    let (_, plain) = compile_native_target(compiler, HELLO, &modules, "@wasi-p2-debug");
    assert_eq!(bytes, plain.unwrap());
    let rows = rows.unwrap().rows().collect::<Vec<_>>();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].property, rows[0].status), (8, 107));
    let source = HELLO.replace("async fn main", "#[require(no_suspend)]async fn main");
    let (s, b) = compile_native_target(compiler, &source, &modules, "@wasi-p2-debug");
    assert!(matches!(s,Value::U64(n) if n&1023==107));
    assert!(b.is_none());
}
#[test]
fn native_p3_debug_emits_actual_nested_policy_and_unknown_warnings() {
    use natk_core::execute_with_artifact_and_diagnostics;
    use wasmparser::{Operator, Parser, Payload};
    for file in [false, true] {
        let release = profiled_wasi_program(file, "@wasi-p3");
        let debug = profiled_wasi_program(file, "@wasi-p3-debug");
        let mut release_branches = 0;
        let mut protocol = None;
        for (bytes, debug) in [(&release, false), (&debug, true)] {
            let modules: Vec<_> = Parser::new(0)
                .parse_all(bytes)
                .filter_map(|p| match p.unwrap() {
                    Payload::ModuleSection {
                        unchecked_range, ..
                    } => Some(&bytes[unchecked_range]),
                    _ => None,
                })
                .collect();
            assert_eq!(modules.len(), 2);
            let bodies: Vec<_> = Parser::new(0)
                .parse_all(modules[1])
                .filter_map(|p| match p.unwrap() {
                    Payload::CodeSectionEntry(body) => Some(body),
                    _ => None,
                })
                .collect();
            assert_eq!(bodies.len(), if file { 16 } else { 10 });
            let physical: Vec<Vec<u8>> = std::iter::once(modules[0].to_vec())
                .chain(
                    bodies
                        .iter()
                        .skip(1)
                        .map(|body| modules[1][body.range()].to_vec()),
                )
                .collect();
            if debug {
                assert_eq!(
                    physical,
                    protocol.take().unwrap(),
                    "all nonpolicy async protocol bodies must remain exact"
                );
            } else {
                protocol = Some(physical);
            }
            let mut exports = Vec::new();
            for payload in Parser::new(0).parse_all(bytes) {
                if let Payload::ComponentExportSection(section) = payload.unwrap() {
                    for export in section {
                        exports.push(export.unwrap().name.name);
                    }
                }
            }
            assert_eq!(exports, ["wasi:cli/run@0.3.0"]);

            let ops = bodies[0]
                .get_operators_reader()
                .unwrap()
                .into_iter()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            assert_eq!(ops.iter().any(|op| matches!(op, Operator::I64Add)), debug);
            let branches = ops
                .iter()
                .filter(|op| matches!(op, Operator::If { .. }))
                .count();
            if debug {
                assert!(branches > release_branches);
            } else {
                release_branches = branches;
            }
            assert!(!ops.iter().any(|op| matches!(op, Operator::Call { .. })));
        }
        assert_ne!(release, debug);
    }
    let compiler = native_compiler();
    let modules = stdio_modules(false);
    let source = HELLO.replace("async fn main", "#[expect(no_suspend)]async fn main");
    let input = pack(&source, &modules, "@wasi-p3-debug");
    let budget = input.len() * 32 + 32768;
    let (s, b, rows) =
        execute_with_artifact_and_diagnostics(compiler, 2_000_000_000, Some(input), budget)
            .unwrap();
    assert_eq!(s, Value::U64(0));
    let bytes = b.unwrap().into_bytes();
    natk_core::verify_wasi_p3(&bytes).unwrap();
    let (_, plain) = compile_native_target(compiler, HELLO, &modules, "@wasi-p3-debug");
    assert_eq!(bytes, plain.unwrap());
    let rows = rows.unwrap().rows().collect::<Vec<_>>();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].property, rows[0].status), (8, 107));
    let source = HELLO.replace("async fn main", "#[require(no_suspend)]async fn main");
    let (s, b) = compile_native_target(compiler, &source, &modules, "@wasi-p3-debug");
    assert!(matches!(s,Value::U64(n) if n&1023==107));
    assert!(b.is_none());
}

#[test]
#[ignore = "requires installed Wasmtime CLI"]
fn native_p3_debug_real_stdout_file_authority_and_no_overwrite() {
    native_profiled_wasi_real_stdout_file_authority_and_no_overwrite([
        "@wasi-p3",
        "@wasi-p3-debug",
    ]);
}
#[test]
#[ignore = "requires installed Wasmtime CLI"]
fn native_p3_debug_real_partial_policy_and_error_settle() {
    use std::process::Command;
    let dir = std::env::temp_dir().join(format!(
        "natk-p3-debug-policy-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("program.wasm");
    for marker in ["@wasi-p3", "@wasi-p3-debug"] {
        let compiler = native_compiler();
        for (policy, expected, success) in [
            (
                CUSTOM.replace("return 2;", "let b:bool=false&&true;return 1+1;"),
                b"abcde".as_slice(),
                true,
            ),
            (
                CUSTOM.replace("return 2;", "return total+1;"),
                b"".as_slice(),
                false,
            ),
            (
                CUSTOM.replace("return 2;", "return 18446744073709551615+1;"),
                b"".as_slice(),
                false,
            ),
        ] {
            let modules = [SourceModule {
                path: "custom",
                source: &policy,
            }];
            let (s, b) = compile_native_target(compiler, CUSTOM_ROOT, &modules, marker);
            assert_eq!(s, Value::U64(0));
            let b = b.unwrap();
            natk_core::verify_wasi_p3(&b).unwrap();
            fs::write(&path, b).unwrap();
            let r = Command::new("wasmtime")
                .arg("run")
                .arg(&path)
                .output()
                .unwrap();
            assert_eq!(r.status.success(), success, "{marker}: {r:?}");
            assert_eq!(r.stdout, expected);
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

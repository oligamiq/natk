use natk_core::{Value, compile, execute_with_output};
use std::{
    io,
    io::Write,
    sync::{Arc, Mutex, atomic::AtomicBool},
};
#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);
impl Write for Sink {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
const SRC: &str = r#"
use core::result::IoResult;
use std::io::stdio::stdout as terminal;
use std::io::writer::write_all as send;
async fn main()->IoResult {
    let out=terminal()?;
    return await send(out,"Hello, world!\n");
}
"#;
#[test]
fn actual_imported_stdout_is_compiled_and_executed() {
    let art = compile(SRC).unwrap();
    let sink = Sink::default();
    let (result, _) = execute_with_output(
        &art,
        100_000,
        Some(Box::new(sink.clone())),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap();
    assert_eq!(result, Value::Enum { tag: 0, payload: 0 });
    assert_eq!(*sink.0.lock().unwrap(), b"Hello, world!\n");
}

#[test]
fn arbitrary_user_library_policy_controls_real_requests_and_finish() {
    use natk_core::{STANDARD_MODULES, SourceModule, compile_with_modules};
    let library = r#"
use core::result::IoResult;
use std::io::error::Output;
fn portion(offset:u64,total:u64)->u64 {
    if offset >= 5 {return 0;}
    if offset >= 4 {return 1;}
    return 2;
}
#[host(stdout_transfer, portion)]
extern async fn primitive(cap:Output, text:str16)->IoResult;
pub async fn emit(cap:Output, text:str16)->IoResult {return await primitive(cap,text);}
"#;
    let src = SRC.replace(
        "use std::io::writer::write_all as send;",
        "use custom::emit as send;",
    );
    let mut modules = STANDARD_MODULES.to_vec();
    modules.push(SourceModule {
        path: "custom",
        source: library,
    });
    #[derive(Clone, Default)]
    struct RequestSink(Arc<Mutex<Vec<Vec<u8>>>>);
    impl Write for RequestSink {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().push(data.to_vec());
            Ok(data.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let artifact = compile_with_modules(&src, &modules).unwrap();
    let sink = RequestSink::default();
    let (result, _) = execute_with_output(
        &artifact,
        100_000,
        Some(Box::new(sink.clone())),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap();
    assert_eq!(result, Value::Enum { tag: 0, payload: 0 });
    assert_eq!(
        *sink.0.lock().unwrap(),
        vec![b"He".to_vec(), b"ll".to_vec(), b"o".to_vec()]
    );
}
#[test]
fn source_ownership_and_host_declarations_enforced() {
    for src in [
        SRC.replace(
            "return await send(out,",
            "let again=out; return await send(out,",
        ),
        SRC.replace("return await send(out,", "return send(out,"),
        SRC.replace("let out=terminal()?;", "let out=terminal();"),
        SRC.replace(
            "return await send(out,\"Hello, world!\\n\");",
            "return IoResult::Ok;",
        ),
    ] {
        assert!(compile(&src).is_err(), "{src}");
    }
}

#[test]
#[ignore = "requires installed Wasmtime CLI for P1/P2/P3"]
fn current_library_and_custom_policy_native_targets() {
    use natk_core::{
        STANDARD_MODULES, SourceModule, compile_wasi_p1, compile_wasi_p1_with_modules,
        compile_wasi_p2, compile_wasi_p2_with_modules, compile_wasi_p3,
        compile_wasi_p3_with_modules,
    };
    use std::{
        fs,
        process::{Command, Stdio},
    };
    const SOURCE: &str = include_str!("../../examples/codes/hello-world.nk");
    let path = std::env::temp_dir().join(format!(
        "natk-stdlib-{}-{}.wasm",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fn run(path: &std::path::Path, wasm: &[u8], expected: &[u8], success: bool) {
        fs::write(path, wasm).unwrap();
        let output = Command::new("wasmtime")
            .arg("run")
            .arg(path)
            .output()
            .unwrap();
        assert_eq!(output.status.success(), success, "{output:?}");
        if !success {
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stderr.is_empty(), "{output:?}");
        }
        assert_eq!(output.stdout, expected);
    }
    for (src, expected) in [
        (SOURCE.to_owned(), b"Hello, world!\n".to_vec()),
        (
            SOURCE.replace("Hello, world!", "竹"),
            "竹\n".as_bytes().to_vec(),
        ),
        (SOURCE.replace("Hello, world!\\n", ""), vec![]),
        (
            SOURCE.replace("Hello, world!\\n", "a\\0\\\"\\\\b"),
            b"a\0\"\\b".to_vec(),
        ),
    ] {
        let artifacts = [
            compile_wasi_p1(&src).unwrap().wasm().to_vec(),
            compile_wasi_p2(&src).unwrap().wasm().to_vec(),
            compile_wasi_p3(&src).unwrap().wasm().to_vec(),
        ];
        for artifact in artifacts {
            run(&path, &artifact, &expected, true);
        }
    }
    let custom = r#"
use core::result::IoResult;
use std::io::error::Output;
fn portion(offset:u64,total:u64)->u64 {
    if offset >= 5 {return 0;}
    if offset >= 4 {return 1;}
    return 2;
}
#[host(stdout_transfer, portion)]
extern async fn primitive(cap:Output, text:str16)->IoResult;
pub async fn emit(cap:Output, text:str16)->IoResult {return await primitive(cap,text);}
"#;
    let src = SRC.replace(
        "use std::io::writer::write_all as send;",
        "use custom::emit as send;",
    );
    for (library, expected, success) in [
        (custom.to_owned(), b"Hello".as_slice(), true),
        (
            custom.replace("return 2;", "return total+1;"),
            b"".as_slice(),
            false,
        ),
        (
            custom.replace(
                "if offset >= 5 {return 0;}",
                "if offset >= 5 {return total+1;}",
            ),
            b"Hello".as_slice(),
            false,
        ),
    ] {
        let mut modules = STANDARD_MODULES.to_vec();
        modules.push(SourceModule {
            path: "custom",
            source: &library,
        });
        let artifacts = [
            compile_wasi_p1_with_modules(&src, &modules)
                .unwrap()
                .wasm()
                .to_vec(),
            compile_wasi_p2_with_modules(&src, &modules)
                .unwrap()
                .wasm()
                .to_vec(),
            compile_wasi_p3_with_modules(&src, &modules)
                .unwrap()
                .wasm()
                .to_vec(),
        ];
        for artifact in artifacts {
            run(&path, &artifact, expected, success);
        }
        modules.pop();
    }
    let swapped = include_str!("../../library/core/result.nk")
        .replace("IoResult { Ok, Err(u64) }", "IoResult { Err(u64), Ok }");
    let mut modules = STANDARD_MODULES.to_vec();
    modules
        .iter_mut()
        .find(|m| m.path == "core::result")
        .unwrap()
        .source = &swapped;
    for artifact in [
        compile_wasi_p1_with_modules(SOURCE, &modules)
            .unwrap()
            .wasm()
            .to_vec(),
        compile_wasi_p2_with_modules(SOURCE, &modules)
            .unwrap()
            .wasm()
            .to_vec(),
        compile_wasi_p3_with_modules(SOURCE, &modules)
            .unwrap()
            .wasm()
            .to_vec(),
    ] {
        run(&path, &artifact, b"Hello, world!\n", true);
    }
    #[cfg(target_os = "linux")]
    {
        let artifacts = [
            compile_wasi_p1(SOURCE).unwrap().wasm().to_vec(),
            compile_wasi_p2(SOURCE).unwrap().wasm().to_vec(),
            compile_wasi_p3(SOURCE).unwrap().wasm().to_vec(),
        ];
        for artifact in artifacts {
            fs::write(&path, artifact).unwrap();
            let full = fs::OpenOptions::new()
                .write(true)
                .open("/dev/full")
                .unwrap();
            let output = Command::new("wasmtime")
                .arg("run")
                .arg(&path)
                .stdout(Stdio::from(full))
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stderr.is_empty(), "{output:?}");
        }
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn historical_direct_stdout_shape_no_longer_has_privileged_lowering() {
    assert!(compile(include_str!("../../examples/codes/hello-world-legacy.nk")).is_err());
}

#[test]
fn explicit_noncopy_resource_try_is_accepted_by_stage0_effect_path() {
    let source = r#"
resource Cap;
#[noncopy] #[try(Ok, Err)]
enum Open { Ok(Cap), Err(u64) }
#[try(Ok,Err)]
enum Outcome { Ok, Err(u64) }
#[host(stdout_open)] extern fn grab()->Open;
fn remaining(offset:u64,total:u64)->u64 {
    if offset >= total {return 0;}
    return total-offset;
}
#[host(stdout_transfer, remaining)] extern async fn send(out:Cap,text:str16)->Outcome;
async fn main()->Outcome {let out=grab()?;return await send(out,"Hello, world!\n");}
"#;
    let art = compile(source).unwrap();
    let sink = Sink::default();
    let (result, _) = execute_with_output(
        &art,
        100_000,
        Some(Box::new(sink.clone())),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap();
    assert_eq!(result, Value::Enum { tag: 0, payload: 0 });
    assert_eq!(*sink.0.lock().unwrap(), b"Hello, world!\n");
    for bad in [
        source.replace("#[noncopy] #[try", "#[noncopy] #[noncopy] #[try"),
        source.replace("#[noncopy] #[try", "#[copy] #[try"),
        source.replace("#[try(Ok,Err)]", "#[noncopy] #[try(Ok,Err)]"),
    ] {
        assert!(compile(&bad).is_err(), "{bad}");
    }
}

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
const HELLO: &str = include_str!("../../examples/codes/hello-world.nk");
const FILE: &str = include_str!("../../examples/codes/hello-file.nk");
fn native_compiler() -> &'static Artifact {
    static COMPILER: OnceLock<Artifact> = OnceLock::new();
    COMPILER.get_or_init(build_native_compiler)
}
fn build_native_compiler() -> Artifact {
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
fn pack(root: &str, modules: &[SourceModule<'_>]) -> Vec<u8> {
    let mut out = format!("\n{}\n{}\n@\n", root.len(), root);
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
    let input = pack(source, modules);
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
    let compiler = native_compiler();
    let source = r#"use custom::Result;use custom::acquire;use custom::send;async fn main()->Result{let cap=acquire()?;return await send("abcdefghi",cap);}"#;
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

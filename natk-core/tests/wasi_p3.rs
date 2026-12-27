use natk_core::compile_wasi_p3;
use wasmparser::{Encoding, Parser, Payload};
const SOURCE: &str = include_str!("../../examples/codes/hello-world.nk");

#[test]
fn native_component_is_generated_from_source_not_prebuilt() {
    let artifact = compile_wasi_p3(SOURCE).unwrap();
    let changed = compile_wasi_p3(&SOURCE.replace("Hello, world!", "竹")).unwrap();
    assert_ne!(artifact.wasm(), changed.wasm());
    let first = Parser::new(0)
        .parse_all(artifact.wasm())
        .next()
        .unwrap()
        .unwrap();
    assert!(matches!(
        first,
        Payload::Version {
            encoding: Encoding::Component,
            ..
        }
    ));
}

#[test]
fn p3_target_rejects_unsupported_or_invalid_programs() {
    for src in [
        "fn main()->u64{return 42;}".to_string(),
        SOURCE.replace("async fn", "fn"),
        SOURCE.replace("await ", ""),
        SOURCE.replace("let mut out", "let out"),
        SOURCE.replace("Hello, world!", "12345678901234567"),
    ] {
        assert!(compile_wasi_p3(&src).is_err(), "{src}");
    }
}

#[test]
fn native_p3_shape_and_strict_profile_separation() {
    use natk_core::{compile, verify_artifact, verify_memoryless, verify_wasi_p3};
    let component = compile_wasi_p3(SOURCE).unwrap();
    verify_wasi_p3(component.wasm()).unwrap();
    assert!(verify_memoryless(component.wasm()).is_err());
    let core = compile(SOURCE).unwrap();
    verify_artifact(&core).unwrap();
    assert!(verify_wasi_p3(core.wasm()).is_err());
    let mut data = Vec::new();
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    for p in Parser::new(0).parse_all(component.wasm()) {
        match p.unwrap() {
            Payload::DataSection(s) => {
                for d in s {
                    data.extend_from_slice(d.unwrap().data);
                }
            }
            Payload::ComponentImportSection(s) => {
                for i in s {
                    imports.push(i.unwrap().name.name);
                }
            }
            Payload::ComponentExportSection(s) => {
                for e in s {
                    exports.push(e.unwrap().name.name);
                }
            }
            _ => {}
        }
    }
    assert_eq!(data, b"Hello, world!\n");
    assert_eq!(imports, ["wasi:cli/types@0.3.0", "wasi:cli/stdout@0.3.0"]);
    assert_eq!(exports, ["wasi:cli/run@0.3.0"]);
}

#[test]
#[ignore = "requires installed WASI P3 Wasmtime CLI"]
fn real_wasmtime_default_run_variable_output_and_error() {
    use std::{
        fs,
        io::Write,
        process::{Command, Stdio},
    };
    let base = std::env::temp_dir().join(format!(
        "natk-p3-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&base).unwrap();
    let path = base.join("main.wasm");
    for (src, expected) in [
        (SOURCE.to_owned(), b"Hello, world!\n".to_vec()),
        (
            SOURCE
                .replace("Hello, world!", "竹")
                .replace("IoResult", "Outcome")
                .replace("Ok, Err(u64)", "Err(u64), Ok"),
            "竹\n".as_bytes().to_vec(),
        ),
        (SOURCE.replace("Hello, world!\\n", ""), vec![]),
        (
            SOURCE.replace("Hello, world!\\n", "a\\0\\\"\\\\b"),
            b"a\0\"\\b".to_vec(),
        ),
    ] {
        let art = compile_wasi_p3(&src).unwrap();
        let mut file = fs::File::create(&path).unwrap();
        file.write_all(art.wasm()).unwrap();
        drop(file);
        let output = Command::new("wasmtime")
            .arg("run")
            .arg(&path)
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output);
        assert_eq!(output.stdout, expected);
    }
    #[cfg(target_os = "linux")]
    {
        let art = compile_wasi_p3(SOURCE).unwrap();
        fs::write(&path, art.wasm()).unwrap();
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
        assert!(output.stderr.is_empty(), "{:?}", output); // no trap diagnostic
        assert_eq!(output.status.code(), Some(1)); // native WASI error result, not a successful return
    }
    fs::remove_file(&path).unwrap();
    fs::remove_dir(&base).unwrap();
}

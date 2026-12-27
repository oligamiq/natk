use natk_core::{Value, compile, execute, execute_with_directory};
use std::{
    fs,
    sync::{Arc, atomic::AtomicBool},
};
const SOURCE: &str = r#"
use core::result::IoResult;
use std::fs::create;
use std::io::write_all;
async fn main()->IoResult{
    let out=create("output.txt")?;
    return await write_all(out,"Hello, world!\n");
}
"#;
#[test]
fn file_only_acquisition_change_with_explicit_directory() {
    let art = compile(SOURCE).unwrap();
    let dir = std::env::temp_dir().join(format!(
        "natk-file-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    assert!(execute(&art, 100_000).is_err()); // never implicit cwd or stdout
    let (result, _) =
        execute_with_directory(&art, 100_000, &dir, Arc::new(AtomicBool::new(false))).unwrap();
    assert_eq!(result, Value::Enum { tag: 0, payload: 0 });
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
    ); // create-new; no overwrite
    assert_eq!(
        fs::read(dir.join("output.txt")).unwrap(),
        b"Hello, world!\n"
    );
    fs::remove_file(dir.join("output.txt")).unwrap();
    fs::remove_dir(dir).unwrap();
}
#[test]
fn path_cannot_escape_explicit_directory() {
    for path in ["../x", "a/b", "/tmp/x", "..", ".", "a\\0b", "a\\\\b"] {
        assert!(
            compile(&SOURCE.replace("output.txt", path)).is_err(),
            "{path}"
        );
    }
}
#[test]
fn native_preview1_has_file_capability() {
    let art = natk_core::compile_wasi_p1(SOURCE).unwrap();
    natk_core::verify_wasi_p1(art.wasm()).unwrap();
    assert_ne!(
        art.wasm(),
        natk_core::compile_wasi_p1(include_str!("../../examples/codes/hello-world.nk"))
            .unwrap()
            .wasm()
    );
}
#[test]
fn native_preview2_has_file_capability() {
    let art = natk_core::compile_wasi_p2(SOURCE).unwrap();
    natk_core::verify_wasi_p2(art.wasm()).unwrap();
}
#[test]
#[ignore = "requires installed Wasmtime native CLI"]
fn real_native_file_targets_and_capability_errors() {
    use std::process::Command;
    let dir = std::env::temp_dir().join(format!("natk-native-file-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for (target, bytes) in [
        (
            "p1",
            natk_core::compile_wasi_p1(SOURCE).unwrap().wasm().to_vec(),
        ),
        (
            "p2",
            natk_core::compile_wasi_p2(SOURCE).unwrap().wasm().to_vec(),
        ),
        (
            "p3",
            natk_core::compile_wasi_p3(SOURCE).unwrap().wasm().to_vec(),
        ),
    ] {
        let artifact = dir.join(format!("{target}.wasm"));
        let output = dir.join("output.txt");
        fs::write(&artifact, bytes).unwrap();
        let run = |authorized: bool| {
            let mut cmd = Command::new("wasmtime");
            cmd.arg("run");
            if authorized {
                cmd.arg("--dir").arg(&dir);
            }
            cmd.arg(&artifact).output().unwrap()
        };
        let missing = run(false);
        assert_eq!(missing.status.code(), Some(1));
        assert!(!output.exists());
        let created = run(true);
        assert!(created.status.success(), "{target}: {:?}", created.stderr);
        assert!(created.stdout.is_empty());
        assert_eq!(fs::read(&output).unwrap(), b"Hello, world!\n");
        let duplicate = run(true);
        assert_eq!(duplicate.status.code(), Some(1));
        assert_eq!(fs::read(&output).unwrap(), b"Hello, world!\n");
        fs::remove_file(output).unwrap();
        fs::remove_file(artifact).unwrap();
    }
    fs::remove_dir(dir).unwrap();
}
#[test]
fn native_preview3_has_file_capability() {
    let art = natk_core::compile_wasi_p3(SOURCE).unwrap();
    natk_core::verify_wasi_p3(art.wasm()).unwrap();
}

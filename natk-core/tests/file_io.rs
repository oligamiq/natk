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

use std::{fs, process::Command};
#[test]
fn static_panic_check_is_source_only_and_build_never_publishes() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("panic.nk");
    let output = dir.path().join("panic.wasm");
    fs::write(
        &source,
        r#"fn main()->u64{let index:u64=7;panic "Index {index}";}"#,
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_natk"))
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap()
    };
    let check = run(&["check", source.to_str().unwrap()]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    assert!(String::from_utf8_lossy(&check.stdout).contains("source-only"));
    let build = run(&[
        "build",
        source.to_str().unwrap(),
        "-o",
        output.to_str().unwrap(),
    ]);
    assert!(!build.status.success());
    assert!(
        String::from_utf8_lossy(&build.stderr).contains("panic reporting/lowering not established")
    );
    assert!(!output.exists());
    fs::write(&source, r#"fn main()->u64{panic "Missing {index}";}"#).unwrap();
    let invalid = run(&["check", source.to_str().unwrap()]);
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("unknown binding index"));
    fs::write(&source, "fn main()->u64{return 42;}").unwrap();
    let ordinary = run(&["check", source.to_str().unwrap()]);
    assert!(ordinary.status.success());
    assert!(ordinary.stdout.is_empty());
}

use std::{
    io::Write,
    process::{Command, Stdio},
};

fn command(args: &[&str], input: &[u8]) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_natk-compiler-wasm"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn frame(source: &str) -> Vec<u8> {
    format!("\n{}\n{source}\n@\n", source.len()).into_bytes()
}

#[test]
fn command_publishes_actual_wasm_and_typed_json_separately() {
    let output = command(
        &["--target", "core-memoryless", "--no-stdlib"],
        &frame("fn main()->u64{42}"),
    );
    assert!(output.status.success());
    assert_eq!(&output.stdout[..4], b"\0asm");
    wasmparser::Validator::new()
        .validate_all(&output.stdout)
        .unwrap();
    let metadata: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(metadata["status"], "ok");
    assert_eq!(metadata["artifact_bytes"], output.stdout.len());
}

#[test]
fn command_failure_never_writes_artifact() {
    let output = command(&[], &frame("fn main()->u64{return false;}"));
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let metadata: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(metadata["status"], "compiler-rejected");
    assert!(!metadata["diagnostics"].as_array().unwrap().is_empty());
}

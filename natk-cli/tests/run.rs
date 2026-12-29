use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const HELLO: &str = include_str!("../../examples/codes/hello-world.nk");
const FILE: &str = include_str!("../../examples/codes/hello-file.nk");
const INPUT: &str = include_str!("../../examples/codes/input-checksum.nk");
const STORAGE: &str = include_str!("../../examples/codes/storage.nk");
const PUBLISH: &str = include_str!("../../examples/codes/publish-bytes.nk");
const OPT: &str = include_str!("../../examples/codes/optimization.nk");

fn command(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_natk"));
    cmd.current_dir(dir);
    cmd
}
fn source(dir: &Path, src: &str) -> PathBuf {
    let file = dir.join("app with space.nk");
    fs::write(&file, src).unwrap();
    file
}
fn run(dir: &Path, src: &str, args: &[&str]) -> Output {
    command(dir)
        .arg("run")
        .arg(source(dir, src))
        .args(args)
        .output()
        .unwrap()
}
fn ok(out: &Output, stdout: &[u8]) {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, stdout);
}
fn fail(out: &Output, message: &str) {
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(message),
        "wanted {message}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn pure_file_no_project_or_side_effects() {
    let d = tempfile::tempdir().unwrap();
    ok(&run(d.path(), "fn main()->u64{return 42;}", &[]), b"42\n");
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}

#[test]
fn actual_stdout_all_targets() {
    let d = tempfile::tempdir().unwrap();
    for target in ["core-memoryless", "wasi-p1", "wasi-p2", "wasi-p3"] {
        ok(
            &run(d.path(), HELLO, &["--target", target]),
            b"Hello, world!\n",
        );
    }
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}

#[test]
fn file_permission_is_explicit_and_preserves_existing_files() {
    let d = tempfile::tempdir().unwrap();
    for target in ["core-memoryless", "wasi-p1", "wasi-p2", "wasi-p3"] {
        let allowed = d.path().join(format!("{target} data"));
        fs::create_dir(&allowed).unwrap();
        let denied = run(d.path(), FILE, &["--target", target]);
        assert!(
            !denied.status.success(),
            "{target} granted ambient file access"
        );
        assert!(!d.path().join("output.txt").exists());
        if target == "core-memoryless" {
            assert_eq!(denied.status.code(), Some(2));
            fail(
                &denied,
                "this program uses filesystem I/O; provide --dir <authorized-directory>",
            );
            let unused = run(
                d.path(),
                "fn main()->u64{return 42;}",
                &["--dir", allowed.to_str().unwrap()],
            );
            assert_eq!(unused.status.code(), Some(2));
            fail(
                &unused,
                "this program does not use filesystem I/O; remove --dir",
            );
        }
        let args = ["--target", target, "--dir", allowed.to_str().unwrap()];
        ok(&run(d.path(), FILE, &args), b"");
        assert_eq!(
            fs::read(allowed.join("output.txt")).unwrap(),
            b"Hello, world!\n"
        );
        let again = run(d.path(), FILE, &args);
        assert!(
            !again.status.success(),
            "{target} silently overwrote existing file"
        );
        assert_eq!(
            fs::read(allowed.join("output.txt")).unwrap(),
            b"Hello, world!\n"
        );
    }
}

#[test]
fn explicit_input_and_storage_and_publication() {
    let d = tempfile::tempdir().unwrap();
    let input = d.path().join("data with space");
    fs::write(&input, [10, 20, 30]).unwrap();
    fail(&run(d.path(), INPUT, &[]), "explicit input/storage");
    ok(
        &run(d.path(), INPUT, &["--input-file", input.to_str().unwrap()]),
        b"60\n",
    );
    fail(&run(d.path(), STORAGE, &[]), "explicit input/storage");
    ok(&run(d.path(), STORAGE, &["--arena-words", "128"]), b"33\n");
    let output = d.path().join("published.bin");
    fail(
        &run(d.path(), PUBLISH, &["--arena-words", "128"]),
        "explicit input/storage",
    );
    ok(
        &run(
            d.path(),
            PUBLISH,
            &[
                "--arena-words",
                "128",
                "--output-file",
                output.to_str().unwrap(),
            ],
        ),
        b"0\n",
    );
    assert_eq!(fs::read(&output).unwrap(), b"NATK");
    fail(
        &run(
            d.path(),
            PUBLISH,
            &[
                "--arena-words",
                "128",
                "--output-file",
                output.to_str().unwrap(),
            ],
        ),
        "Cannot create",
    );
    assert_eq!(fs::read(&output).unwrap(), b"NATK");
}

#[test]
fn diagnostics_actual_errors_and_optimization_evidence() {
    let d = tempfile::tempdir().unwrap();
    fail(&run(d.path(), "fn main(){", &[]), "Parse");
    fail(&run(d.path(), "fn main()->u64{return false;}", &[]), "Type");
    fail(
        &run(
            d.path(),
            include_str!("../../book/examples/negative-require.nk"),
            &[],
        ),
        "optimization",
    );
    let report = run(d.path(), OPT, &["--optimization-report"]);
    ok(&report, b"2049\n");
    assert!(String::from_utf8_lossy(&report.stderr).contains("Verified"));
}

#[test]
fn explicit_guards_and_unsupported_args() {
    let d = tempfile::tempdir().unwrap();
    for args in [
        vec!["--target", "nope"],
        vec!["--unknown"],
        vec!["--target", "core-memoryless", "--target", "wasi-p1"],
        vec!["--arena-words"],
        vec!["--fuel", "0"],
        vec!["--", "argument"],
        vec!["--target", "wasi-p1", "--input-file", "anything"],
        vec!["--dir", "nonexistent"],
    ] {
        let out = run(d.path(), HELLO, &args);
        assert_eq!(
            out.status.code(),
            Some(2),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
#[test]
fn no_ambient_test_host() {
    let d = tempfile::tempdir().unwrap();
    fail(
        &run(
            d.path(),
            "async fn main()->u64{return await test::pending_once(42);}",
            &[],
        ),
        "test host",
    );
}
#[test]
fn explicit_module_and_no_overwrite_emission() {
    let d = tempfile::tempdir().unwrap();
    let m = d.path().join("dependency module.nk");
    fs::write(&m, "pub fn answer()->u64{return 42;}").unwrap();
    let output = d.path().join("out.wasm");
    let args = [
        "--module",
        "dep",
        m.to_str().unwrap(),
        "--emit-wasm",
        output.to_str().unwrap(),
    ];
    ok(
        &run(
            d.path(),
            "use dep::answer;fn main()->u64{return answer();}",
            &args,
        ),
        b"42\n",
    );
    let before = fs::read(&output).unwrap();
    assert!(before.starts_with(b"\0asm"));
    fail(
        &run(
            d.path(),
            "use dep::answer;fn main()->u64{return answer();}",
            &args,
        ),
        "Cannot create",
    );
    assert_eq!(fs::read(&output).unwrap(), before);
}
#[test]
fn missing_runtime_is_reported_not_silently_substituted() {
    let d = tempfile::tempdir().unwrap();
    let out = command(d.path())
        .env("PATH", d.path())
        .arg("run")
        .arg(source(d.path(), HELLO))
        .args(["--target", "wasi-p3"])
        .output()
        .unwrap();
    fail(&out, "wasmtime");
}

#[test]
fn help_and_version_require_no_source_or_permissions() {
    let d = tempfile::tempdir().unwrap();
    for args in [&["-h"][..], &["--help"], &["help"]] {
        let out = command(d.path()).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert!(out.stderr.is_empty());
        let help = String::from_utf8(out.stdout).unwrap();
        assert!(help.contains("Usage: natk <command>"));
        assert!(help.contains("run"));
        assert!(!help.contains("build") && !help.contains("check") && !help.contains("new"));
    }
    for args in [&["run", "-h"][..], &["run", "--help"], &["help", "run"]] {
        let out = command(d.path()).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert!(out.stderr.is_empty());
        let help = String::from_utf8(out.stdout).unwrap();
        assert!(help.contains("Usage: natk run <source.nk>"));
        assert!(help.contains("--dir"));
    }
    for args in [&["-V"][..], &["--version"]] {
        let out = command(d.path()).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(0));
        assert!(out.stderr.is_empty());
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            concat!("natk ", env!("CARGO_PKG_VERSION"), "\n")
        );
    }
    for args in [
        &["bogus"][..],
        &["--bogus"],
        &["help", "bogus"],
        &["run", "--bogus"],
        &["-h", "--bogus"],
    ] {
        let out = command(d.path()).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty());
        assert!(!out.stderr.is_empty());
    }
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
}

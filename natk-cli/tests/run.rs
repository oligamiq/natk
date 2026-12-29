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
        let denied_stderr = String::from_utf8_lossy(&denied.stderr);
        assert!(
            denied_stderr.contains("warning: this program uses filesystem I/O"),
            "{target}: {denied_stderr}"
        );
        let strict = run(
            d.path(),
            FILE,
            &["--target", target, "--permission-policy", "strict"],
        );
        assert_eq!(strict.status.code(), Some(2));
        fail(
            &strict,
            "this program uses filesystem I/O; provide --dir <authorized-directory>",
        );
        assert!(!d.path().join("output.txt").exists());
        if target == "core-memoryless" {
            assert_eq!(denied.status.code(), Some(1));
            fail(&denied, "I/O error kind=1, written=0");
        }
        let unused_src = if target == "core-memoryless" {
            "fn main()->u64{return 42;}"
        } else {
            HELLO
        };
        let unused = run(
            d.path(),
            unused_src,
            &["--target", target, "--dir", allowed.to_str().unwrap()],
        );
        let unused_stdout: &[u8] = if target == "core-memoryless" {
            b"42\n"
        } else {
            b"Hello, world!\n"
        };
        ok(&unused, unused_stdout);
        assert!(
            String::from_utf8_lossy(&unused.stderr)
                .contains("warning: this program does not use filesystem I/O")
        );
        let strict_unused = run(
            d.path(),
            unused_src,
            &[
                "--target",
                target,
                "--dir",
                allowed.to_str().unwrap(),
                "--permission-policy",
                "strict",
            ],
        );
        assert_eq!(strict_unused.status.code(), Some(2));
        fail(
            &strict_unused,
            "this program does not use filesystem I/O; remove --dir",
        );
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
        assert!(help.contains("build") && help.contains("check") && help.contains("verify"));
        assert!(help.contains("new") && help.contains("init"));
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

fn build(dir: &Path, src: &str, args: &[&str]) -> Output {
    command(dir)
        .arg("build")
        .arg(source(dir, src))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn build_without_running_or_authorizing_guest_io() {
    let d = tempfile::tempdir().unwrap();
    let output = build(d.path(), "fn main()->u64{return 42;}", &[]);
    ok(&output, b"");
    let default = d.path().join("app with space.wasm");
    let pure = fs::read(&default).unwrap();
    assert_eq!(pure.len(), 39);
    assert!(
        Command::new("wasm-tools")
            .arg("validate")
            .arg(&default)
            .status()
            .unwrap()
            .success()
    );
    fail(
        &build(d.path(), "fn main()->u64{return 7;}", &[]),
        "choose a new output path with -o",
    );
    assert_eq!(fs::read(&default).unwrap(), pure);
    let out = d.path().join("file.wasm");
    ok(&build(d.path(), FILE, &["-o", out.to_str().unwrap()]), b"");
    assert!(out.exists());
    assert!(!d.path().join("output.txt").exists());
    assert!(
        Command::new("wasm-tools")
            .arg("validate")
            .arg(&out)
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn build_standard_wasi_artifacts_without_runtime_in_path() {
    let d = tempfile::tempdir().unwrap();
    for target in ["wasi-p1", "wasi-p2", "wasi-p3"] {
        let out = d.path().join(format!("{target}.wasm"));
        let result = command(d.path())
            .env("PATH", d.path())
            .arg("build")
            .arg(source(d.path(), HELLO))
            .args(["--target", target, "--output", out.to_str().unwrap()])
            .output()
            .unwrap();
        ok(&result, b"");
        assert!(
            Command::new("wasm-tools")
                .arg("validate")
                .arg(&out)
                .status()
                .unwrap()
                .success()
        );
        ok(
            &Command::new("wasmtime")
                .arg("run")
                .arg(&out)
                .output()
                .unwrap(),
            b"Hello, world!\n",
        );
    }
    let out = d.path().join("file-p3.wasm");
    ok(
        &build(
            d.path(),
            FILE,
            &["--target", "wasi-p3", "--output", out.to_str().unwrap()],
        ),
        b"",
    );
    assert!(!d.path().join("output.txt").exists());
}

#[test]
fn build_options_and_compiler_diagnostics() {
    let d = tempfile::tempdir().unwrap();
    for args in [
        &["build", "--help"][..],
        &["build", "-h"],
        &["help", "build"],
    ] {
        let out = command(d.path()).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}");
        assert!(out.stderr.is_empty());
        assert!(String::from_utf8_lossy(&out.stdout).contains("Usage: natk build <source.nk>"));
    }
    fail(
        &command(d.path()).arg("build").output().unwrap(),
        "explicit source",
    );
    for args in [
        vec!["--target", "bad"],
        vec!["--dir", "."],
        vec!["--fuel", "1"],
        vec!["--output", "x.txt"],
        vec!["--emit-wasm", "x.wasm"],
        vec!["-o", "first.wasm", "--output", "second.wasm"],
    ] {
        let r = build(d.path(), HELLO, &args);
        assert_eq!(
            r.status.code(),
            Some(2),
            "{args:?}: {}",
            String::from_utf8_lossy(&r.stderr)
        );
    }
    let out = d.path().join("bad.wasm");
    fail(
        &build(d.path(), "fn main(){", &["-o", out.to_str().unwrap()]),
        "Parse",
    );
    assert!(!out.exists());
    fail(
        &build(
            d.path(),
            include_str!("../../book/examples/negative-require.nk"),
            &["-o", out.to_str().unwrap()],
        ),
        "optimization",
    );
    assert!(!out.exists());
    let module = d.path().join("dep.nk");
    fs::write(&module, "pub fn answer()->u64{return 42;}").unwrap();
    let output = d.path().join("module.wasm");
    ok(
        &build(
            d.path(),
            "use dep::answer;fn main()->u64{return answer();}",
            &[
                "--module",
                "dep",
                module.to_str().unwrap(),
                "-o",
                output.to_str().unwrap(),
            ],
        ),
        b"",
    );
    let proof = d.path().join("proof.wasm");
    let opt = build(
        d.path(),
        OPT,
        &["--optimization-report", "-o", proof.to_str().unwrap()],
    );
    ok(&opt, b"");
    assert!(String::from_utf8_lossy(&opt.stderr).contains("Verified"));
}

#[test]
fn check_compiles_without_execution_or_output() {
    let d = tempfile::tempdir().unwrap();
    let file = source(d.path(), FILE);
    let out = command(d.path())
        .env("PATH", d.path())
        .arg("check")
        .arg(&file)
        .output()
        .unwrap();
    ok(&out, b"");
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
    let type_error = source(d.path(), "fn main()->u64{return false;}");
    fail(
        &command(d.path())
            .arg("check")
            .arg(type_error)
            .output()
            .unwrap(),
        "Type",
    );
    let requirement = source(
        d.path(),
        include_str!("../../book/examples/negative-require.nk"),
    );
    fail(
        &command(d.path())
            .arg("check")
            .arg(requirement)
            .output()
            .unwrap(),
        "optimization",
    );
    let denied = command(d.path())
        .arg("check")
        .arg(&file)
        .args(["--dir", "."])
        .output()
        .unwrap();
    assert_eq!(denied.status.code(), Some(2));
    assert!(!d.path().join("output.txt").exists());
}
#[test]
fn verify_reports_actual_proofs_and_nonfatal_expectations() {
    let d = tempfile::tempdir().unwrap();
    let file = source(d.path(), OPT);
    let result = command(d.path()).arg("verify").arg(&file).output().unwrap();
    ok(&result, b"Artifact verified\n");
    let report = String::from_utf8_lossy(&result.stderr);
    assert!(report.contains("Verified") && report.contains("Wasm function"));
    assert!(report.contains("warning") && report.contains("Retained"));
    for target in ["wasi-p1", "wasi-p2", "wasi-p3"] {
        let file = source(d.path(), HELLO);
        let result = command(d.path())
            .env("PATH", d.path())
            .arg("verify")
            .arg(file)
            .args(["--target", target])
            .output()
            .unwrap();
        ok(&result, b"Artifact verified\n");
    }
    let file = source(
        d.path(),
        include_str!("../../book/examples/negative-require.nk"),
    );
    fail(
        &command(d.path()).arg("verify").arg(file).output().unwrap(),
        "optimization",
    );
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}

#[test]
fn runtime_and_compile_diagnostics_do_not_dump_help() {
    let d = tempfile::tempdir().unwrap();
    for out in [
        run(d.path(), FILE, &[]),
        run(d.path(), HELLO, &["--dir", "not-present"]),
        run(d.path(), "fn main(){", &[]),
        run(d.path(), FILE, &["--target", "wasi-p3"]),
        run(d.path(), INPUT, &[]),
    ] {
        assert!(!out.status.success());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!stderr.contains("Usage: natk"), "{stderr}");
        assert!(!stderr.contains("--optimization-report"), "{stderr}");
    }
    let unknown = run(d.path(), HELLO, &["--not-an-option"]);
    assert_eq!(unknown.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&unknown.stderr);
    assert!(stderr.contains("Usage: natk run <source.nk> [options]"));
    assert!(stderr.contains("natk run --help"));
    assert!(!stderr.contains("--optimization-report"));
}

#[test]
fn new_creates_runnable_project_and_manifest_commands() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("my-project");
    let out = command(d.path()).arg("new").arg(&root).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let manifest = fs::read_to_string(root.join("natk.toml")).unwrap();
    assert!(manifest.contains("name = \"my-project\""));
    assert!(manifest.contains("target = \"core-memoryless\""));
    assert!(root.join("src/main.nk").exists());
    ok(
        &command(&root).arg("run").output().unwrap(),
        b"Hello, world!\n",
    );
    ok(&command(&root).arg("check").output().unwrap(), b"");
    ok(
        &command(&root).arg("verify").output().unwrap(),
        b"Artifact verified\n",
    );
    ok(&command(&root).arg("build").output().unwrap(), b"");
    let wasm = root.join("src/main.wasm");
    assert!(
        Command::new("wasm-tools")
            .arg("validate")
            .arg(&wasm)
            .status()
            .unwrap()
            .success()
    );
    assert!(!root.join("target").exists());
    assert!(!root.join("natk.lock").exists());
    fail(
        &command(d.path()).arg("new").arg(&root).output().unwrap(),
        "already exists",
    );
    assert_eq!(
        fs::read_to_string(root.join("natk.toml")).unwrap(),
        manifest
    );
}

#[test]
fn init_preserves_files_and_supports_wasi_manifest_target() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("project with spaces");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("notes.txt"), "keep").unwrap();
    let out = command(&root)
        .args(["init", "--name", "wasi-sample", "--target", "wasi-p3"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(fs::read(root.join("notes.txt")).unwrap(), b"keep");
    ok(
        &command(&root).arg("run").output().unwrap(),
        b"Hello, world!\n",
    );
    ok(&command(&root).arg("build").output().unwrap(), b"");
    let wasm = root.join("src/main.wasm");
    assert!(
        Command::new("wasm-tools")
            .arg("validate")
            .arg(&wasm)
            .status()
            .unwrap()
            .success()
    );
    ok(
        &Command::new("wasmtime")
            .arg("run")
            .arg(&wasm)
            .output()
            .unwrap(),
        b"Hello, world!\n",
    );
    fail(
        &command(&root).arg("init").output().unwrap(),
        "already exists",
    );
    let conflict = d.path().join("conflict");
    fs::create_dir_all(conflict.join("src")).unwrap();
    fs::write(conflict.join("src/main.nk"), "keep").unwrap();
    fail(
        &command(&conflict).arg("init").output().unwrap(),
        "already exists",
    );
    assert_eq!(fs::read(conflict.join("src/main.nk")).unwrap(), b"keep");
    assert!(!conflict.join("natk.toml").exists());
}

#[test]
fn manifest_is_explicitly_validated_and_standalone_ignores_it() {
    let d = tempfile::tempdir().unwrap();
    fs::create_dir(d.path().join("src")).unwrap();
    fs::write(d.path().join("src/main.nk"), HELLO).unwrap();
    let manifest = d.path().join("natk.toml");
    let base =
        "[package]\nname = \"test\"\nversion = \"0.1.0\"\n[build]\ntarget = \"core-memoryless\"\n";
    for (suffix, message) in [
        ("[dependencies]\nfoo = \"1\"\n", "unsupported"),
        ("[workspace]\nmembers=[]\n", "unsupported"),
    ] {
        fs::write(&manifest, format!("{base}{suffix}")).unwrap();
        fail(&command(d.path()).arg("build").output().unwrap(), message);
        assert!(!d.path().join("src/main.wasm").exists());
        ok(&run(d.path(), "fn main()->u64{return 42;}", &[]), b"42\n");
    }
    fs::write(&manifest, base.replace("core-memoryless", "invalid-target")).unwrap();
    fail(
        &command(d.path()).arg("run").output().unwrap(),
        "unsupported target",
    );
    fs::write(&manifest, "[broken").unwrap();
    fail(
        &command(d.path()).arg("check").output().unwrap(),
        "Invalid manifest",
    );
}

#[test]
fn manifest_permission_policy_is_configurable_without_grants() {
    let d = tempfile::tempdir().unwrap();
    fs::create_dir(d.path().join("src")).unwrap();
    fs::write(d.path().join("src/main.nk"), FILE).unwrap();
    let base =
        "[package]\nname = \"test\"\nversion = \"0.1.0\"\n[build]\ntarget = \"core-memoryless\"\n";
    let manifest = d.path().join("natk.toml");
    fs::write(
        &manifest,
        format!("{base}[run]\npermission-policy = \"strict\"\n"),
    )
    .unwrap();
    let out = command(d.path()).arg("run").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("warning:"));
    let warn = command(d.path())
        .args(["run", "--permission-policy", "warn"])
        .output()
        .unwrap();
    assert_eq!(warn.status.code(), Some(1));
    fail(&warn, "I/O error kind=1, written=0");
    assert!(String::from_utf8_lossy(&warn.stderr).contains("warning:"));
    assert!(!d.path().join("output.txt").exists());
    fs::write(
        &manifest,
        format!("{base}[run]\npermission-policy = \"bogus\"\n"),
    )
    .unwrap();
    fail(
        &command(d.path()).arg("run").output().unwrap(),
        "permission-policy must be warn or strict",
    );
}

#[test]
fn expand_shows_actual_linked_ast_with_resolved_aliases() {
    let d = tempfile::tempdir().unwrap();
    let dep = d.path().join("dependency.nk");
    fs::write(&dep, "pub fn answer()->u64{return 42;}").unwrap();
    let root = source(
        d.path(),
        "use dep::answer as local; fn main()->u64{return local();}",
    );
    let out = command(d.path())
        .arg("expand")
        .arg(&root)
        .args(["--module", "dep", dep.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let ast = String::from_utf8(out.stdout).unwrap();
    assert!(ast.contains("Linked AST"));
    assert!(ast.matches("dep::answer").count() >= 2, "{ast}");
    assert!(!ast.contains("\"local\""), "{ast}");
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 2);
    let invalid = source(
        d.path(),
        "use missing::answer;fn main()->u64{return answer();}",
    );
    fail(
        &command(d.path())
            .arg("expand")
            .arg(invalid)
            .output()
            .unwrap(),
        "unknown imported module",
    );
}

#[test]
fn expand_wat_prints_final_optimized_artifact_without_runtime() {
    let d = tempfile::tempdir().unwrap();
    let file = source(d.path(), "fn main()->u64{return 42;}");
    for flags in [&["--stage", "wasm"][..], &["--wat"]] {
        let out = command(d.path())
            .env("PATH", d.path())
            .arg("expand")
            .arg(&file)
            .args(flags)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let wat = String::from_utf8(out.stdout).unwrap();
        assert!(wat.starts_with("(module"));
        assert_eq!(wat.matches("(func (;").count(), 1, "{wat}");
        assert!(wat.contains("i64.const 42") && wat.contains("export \"_start\""));
    }
    let err = source(
        d.path(),
        include_str!("../../book/examples/negative-require.nk"),
    );
    fail(
        &command(d.path())
            .arg("expand")
            .arg(err)
            .arg("--wat")
            .output()
            .unwrap(),
        "optimization",
    );
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}

const ROUNDTRIP_TRY: &str = r#"
#[noncopy] enum Counter { Count(u64) }
#[try(Ok,Err)] enum Outcome { Ok(u64), Err(u64) }
fn attempt(ok:bool)->Outcome {
    if ok { return Outcome::Ok(1); } else { return Outcome::Err(7); }
}
fn update(c:&mut Counter, ok:bool)->Outcome {
    let delta = attempt(ok)?;
    c.payload = c.payload + delta;
    return Outcome::Ok(c.payload);
}
fn read(c:&Counter)->u64 { return c.payload; }
fn finish(c:Counter)->u64 { match c { Counter::Count(n)=>{return n;}, } }
fn main()->u64 {
    let mut c=Counter::Count(41);
    match update(&mut c,false) { Outcome::Ok(n)=>{}, Outcome::Err(e)=>{}, }
    match update(&mut c,true) { Outcome::Ok(n)=>{}, Outcome::Err(e)=>{}, }
    let v=read(&c);
    return v + finish(c);
}
"#;

#[test]
fn semantic_lowering_exposes_actual_owner_roundtrip_and_try_branches() {
    let d = tempfile::tempdir().unwrap();
    let file = source(d.path(), ROUNDTRIP_TRY);
    let out = command(d.path())
        .arg("expand")
        .arg(&file)
        .args(["--stage", "lowered"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lowered = String::from_utf8(out.stdout).unwrap();
    for value in [
        "Typed semantic lowering",
        "function update",
        "Counter [i64, i64]",
        "loan_mut",
        "loan_shared",
        "call update",
        "restore_owner",
        "try_branch",
        "success_tag=0",
        "error_tag=1",
        "return_residual",
        "return_owner",
        "edge=TryResidual",
        "edge=Explicit",
        "abi_params=[i64, i64, i32]",
        "abi_results=[i64, i64, i64, i64]",
        "result_offset=2",
        "success_payload",
        "Outcome [i64, i64]",
    ] {
        assert!(lowered.contains(value), "missing {value:?}: {lowered}");
    }
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
    ok(
        &command(d.path()).arg("run").arg(&file).output().unwrap(),
        b"84\n",
    );
    let invalid = source(
        d.path(),
        &ROUNDTRIP_TRY.replace("update(&mut c,false)", "update(&c,false)"),
    );
    fail(
        &command(d.path())
            .arg("expand")
            .arg(invalid)
            .args(["--stage", "lowered"])
            .output()
            .unwrap(),
        "owner loan mode mismatch",
    );
}

#[test]
fn semantic_lowering_uses_real_effect_plan_for_file_try_and_await() {
    let d = tempfile::tempdir().unwrap();
    let file = source(d.path(), FILE);
    for target in ["core-memoryless", "wasi-p1", "wasi-p2", "wasi-p3"] {
        let out = command(d.path())
            .arg("expand")
            .arg(&file)
            .args(["--stage", "lowered", "--target", target])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{target}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let report = String::from_utf8(out.stdout).unwrap();
        for evidence in [
            "effect_plan",
            "file \"output.txt\"",
            "try_branch",
            "fallible=true",
            "return_residual",
            "transfer_owner",
            "bytes=14",
            "success_tag=0",
            "error_tag=1",
        ] {
            assert!(
                report.contains(evidence),
                "{target}: missing {evidence}: {report}"
            );
        }
    }
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}

#[test]
fn semantic_lowering_rejects_incompatible_try_and_live_owner() {
    let d = tempfile::tempdir().unwrap();
    let invalid = r#"
#[try(Ok,Err)] enum A { Ok(u64), Err(u64) }
#[try(Ok,Err)] enum B { Ok(u64), Err(u64) }
fn f()->A { return A::Err(7); }
fn bad()->B { let v=f()?; return B::Ok(v); }
fn main()->u64 { return 0; }
"#;
    let file = source(d.path(), invalid);
    fail(
        &command(d.path())
            .arg("expand")
            .arg(file)
            .args(["--stage", "lowered"])
            .output()
            .unwrap(),
        "incompatible Try residual",
    );
    let live = r#"
#[noncopy] enum Owner { Value(u64) }
#[try(Ok,Err)] enum Result { Ok(u64), Err(u64) }
fn f()->Result { return Result::Err(7); }
fn bad(o:Owner)->Result { let v=f()?; match o { Owner::Value(n)=>{return Result::Ok(n+v);}, } }
fn main()->u64 {return 0;}
"#;
    let file = source(d.path(), live);
    fail(
        &command(d.path())
            .arg("expand")
            .arg(file)
            .args(["--stage", "lowered"])
            .output()
            .unwrap(),
        "live nonCopy owner",
    );
}
// Append natk-cli/tests/run.rs after finite/state match integration.
#[test]
fn expand_machine_matches_actual_typed_decision_partitions() {
    let d = tempfile::tempdir().unwrap();
    let src = r#"
    enum State{Start,Done,Other}
    fn classify(c:u64)->u64{return match c{0..=4|6=>42,_=>7};}
    fn route(state:State,amount:u64)->u64{return 'dispatch: match state{
      State::Start=>{continue 'dispatch State::Done;},
      State::Done=>{break 'dispatch amount;},
      State::Other=>{break 'dispatch 2;},
    };}
    fn main()->u64{let mut c:u64=6;return route(State::Start,classify(c));}
    "#;
    let file = source(d.path(), src);
    let ast = command(d.path()).arg("expand").arg(&file).output().unwrap();
    assert!(ast.status.success(), "{:?}", ast.stderr);
    let ast = String::from_utf8(ast.stdout).unwrap();
    assert!(ast.contains("FiniteMatch") && ast.contains("StateMatch"));
    let typed = command(d.path())
        .arg("expand")
        .arg(&file)
        .args(["--stage", "lowered"])
        .output()
        .unwrap();
    assert!(typed.status.success(), "{:?}", typed.stderr);
    let typed = String::from_utf8(typed.stdout).unwrap();
    for evidence in [
        "finite_dispatch u64 [i64] -> u64 [i64]",
        "partition 0..=4 => arm=0",
        "partition 5..=5 => arm=1",
        "partition 6..=6 => arm=0",
        "partition 7..=18446744073709551615 => arm=1",
        "state_dispatch 'dispatch State [i64, i64] -> u64 [i64]",
        "transition arm=0 redispatch",
        "transition arm=1 break",
        "transition arm=2 break",
    ] {
        assert!(typed.contains(evidence), "{evidence}: {typed}");
    }
    ok(
        &command(d.path()).arg("run").arg(&file).output().unwrap(),
        b"42\n",
    );
    let wat = command(d.path())
        .arg("expand")
        .arg(&file)
        .arg("--wat")
        .output()
        .unwrap();
    assert!(wat.status.success(), "{:?}", wat.stderr);
    assert!(String::from_utf8(wat.stdout).unwrap().contains("(module"));
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}

#[test]
fn optimized_terminal_tree_preserves_explicit_semantic_owner_edges() {
    let d = tempfile::tempdir().unwrap();
    let file = source(
        d.path(),
        r#"
#[noncopy] enum Counter{Count(u64)}
fn update(c:&mut Counter,b:bool)->u64 {
    if b { c.payload=c.payload+1; return c.payload; }
    else { c.payload=c.payload+2; return c.payload; }
}
fn take(c:Counter)->u64{match c{Counter::Count(n)=>{return n;},}}
fn main()->u64{let mut c=Counter::Count(40);let n=update(&mut c,true);return n+take(c);}
"#,
    );
    let out = command(d.path())
        .arg("expand")
        .arg(&file)
        .args(["--stage", "lowered"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report = String::from_utf8(out.stdout).unwrap();
    let function = report.split("function take").next().unwrap();
    assert_eq!(function.matches("edge=Explicit").count(), 2, "{function}");
    assert!(!function.contains("edge=Fallthrough"), "{function}");
    let out = command(d.path())
        .arg("expand")
        .arg(&file)
        .args(["--stage", "wasm"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let wat = String::from_utf8(out.stdout).unwrap();
    assert!(!wat.lines().any(|line| line.trim() == "return"), "{wat}");
    ok(
        &command(d.path()).arg("run").arg(&file).output().unwrap(),
        b"82\n",
    );
}

#[test]
fn source_read_is_explicit_bounded_and_read_only() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("main.nk"), b"unapproved").unwrap();
    fs::write(d.path().join("chosen.txt"), b"abcdefghi").unwrap();
    let src = include_str!("../../examples/codes/source-read.nk");
    ok(
        &run(
            d.path(),
            src,
            &[
                "--source-file",
                "main.nk",
                "chosen.txt",
                "--arena-words",
                "4",
            ],
        ),
        b"909\n",
    );
    assert_eq!(fs::read(d.path().join("chosen.txt")).unwrap(), b"abcdefghi");
    let denied = run(d.path(), src, &["--arena-words", "4"]);
    ok(&denied, b"1301\n");
    assert!(
        String::from_utf8_lossy(&denied.stderr)
            .contains("warning: this program uses source-file I/O")
    );
    fail(
        &run(
            d.path(),
            src,
            &["--arena-words", "4", "--permission-policy", "strict"],
        ),
        "provide --source-file",
    );
    fail(
        &run(d.path(), src, &["--source-file", "main.nk", "chosen.txt"]),
        "requires explicit --arena-words",
    );
    fail(
        &run(
            d.path(),
            src,
            &[
                "--source-file",
                "../main.nk",
                "chosen.txt",
                "--arena-words",
                "4",
            ],
        ),
        "invalid or duplicate source alias",
    );
    fail(
        &run(
            d.path(),
            src,
            &["--source-file", "main.nk", ".", "--arena-words", "4"],
        ),
        "not an ordinary file",
    );
    fail(
        &run(
            d.path(),
            src,
            &[
                "--source-file",
                "main.nk",
                "chosen.txt",
                "--arena-words",
                "4",
                "--target",
                "wasi-p2",
            ],
        ),
        "only available for the Core target",
    );
    fail(
        &run(
            d.path(),
            "fn main()->u64{42}",
            &[
                "--source-file",
                "main.nk",
                "chosen.txt",
                "--arena-words",
                "4",
            ],
        ),
        "authorizations must match the artifact",
    );
}

#[test]
fn source_read_can_publish_owned_bytes_without_overwrite() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("chosen.txt"), b"abc").unwrap();
    let src = r#"
use alloc::words::Provider;use alloc::words::Block;use alloc::words::ProviderResult;use alloc::words::BlockResult;use alloc::words::Closing;
use alloc::words::open as provider_open;use alloc::words::allocate;use alloc::words::close as block_close;use alloc::words::finish;
use alloc::publish::Publication;use alloc::publish::publish;
use std::fs::source::Open;use std::fs::source::Read;use std::fs::source::open;use std::fs::source::read;use std::fs::source::close;
fn step(b:&mut Block)->u64{match open("a.nk"){Open::Ok(f)=>{let mut file=f;let r=read(&mut file,&mut b,3);close(file);match r{Read::Bytes(n)=>{return n;},Read::End=>{return 0;},Read::Err(e)=>{return 100+e;},}},Open::Err(e)=>{return 200+e;},}}
fn work(p:&Provider)->u64{match allocate(&p,3){BlockResult::Ok(b)=>{let mut block=b;let n=step(&mut block);if n!=3{block_close(block);return n+1000;}match publish(block){Publication::Ok=>{return 0;},Publication::Err(owner)=>{block_close(owner);return 300;},}},BlockResult::Err(e)=>{return 400+e;},}}
fn settle(p:Provider,n:u64)->u64{match finish(p){Closing::Closed=>{return n;},Closing::Busy(p2)=>{return settle(p2,n);},}}
fn main()->u64{match provider_open(){ProviderResult::Ok(p)=>{let n=work(&p);return settle(p,n);},ProviderResult::Err(e)=>{return 500+e;},}}
"#;
    let args = [
        "--source-file",
        "a.nk",
        "chosen.txt",
        "--arena-words",
        "3",
        "--output-file",
        "out.bin",
    ];
    ok(&run(d.path(), src, &args), b"0\n");
    assert_eq!(fs::read(d.path().join("out.bin")).unwrap(), b"abc");
    fail(
        &run(d.path(), src, &args),
        "Cannot create authorized artifact",
    );
    assert_eq!(fs::read(d.path().join("out.bin")).unwrap(), b"abc");
    assert_eq!(fs::read(d.path().join("chosen.txt")).unwrap(), b"abc");
}

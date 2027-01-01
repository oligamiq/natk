// The compiler build CLI is separate from application emission profiles.
// These small trusted Git fixtures test dispatch only; real artifact tests
// run against the existing verified compiler command in the compiler profile CI.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const TOOLS: &[&str] = &[
    "build_compiler_variant.py",
    "bundle_compiler_features.py",
    "compiler_feature_overlay.py",
    "compiler_features.py",
    "bundle_bootstrap.py",
    "package_native_compiler_p2.py",
];
const SHA: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const REV: &str = "0000000000000000000000000000000000000000";

fn command(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_natk"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn ok(output: Output) -> Output {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn fail(output: Output, expected: &str) {
    assert!(!output.status.success(), "unexpected success");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(expected),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn git(dir: &Path, args: &[&str]) -> Output {
    ok(Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap())
}

fn fixture(dir: &Path) -> (PathBuf, String) {
    let root = dir.join("trusted source tree");
    fs::create_dir(&root).unwrap();
    fs::create_dir(root.join("tools")).unwrap();
    git(&root, &["init", "-q"]);
    for tool in TOOLS {
        let text = if *tool == "build_compiler_variant.py" {
            // This fixture does not pretend to compile. Verify that the CLI
            // forwards exact parsed values and absolute caller-relative paths.
            r#"import pathlib, sys
args = sys.argv[1:]
def get(flag): return args[args.index(flag)+1]
pathlib.Path(get('--output')).open('xb').write(b'dispatch fixture only')
pathlib.Path(get('--manifest')).open('x').write('\n'.join(args))
"#
        } else {
            "# tracked fixture only\n"
        };
        fs::write(root.join("tools").join(tool), text).unwrap();
    }
    git(&root, &["add", "tools"]);
    git(
        &root,
        &[
            "-c",
            "user.name=Natk Test",
            "-c",
            "user.email=natk@test.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "fixture",
        ],
    );
    let revision = String::from_utf8(git(&root, &["rev-parse", "HEAD"]).stdout)
        .unwrap()
        .trim()
        .to_owned();
    (root, revision)
}

#[test]
fn separate_compiler_help_and_application_options() {
    let d = tempfile::tempdir().unwrap();
    let help = ok(command(d.path(), &["compiler", "build", "--help"]));
    let help = String::from_utf8(help.stdout).unwrap();
    assert!(help.contains("--compiler-profile"));
    assert!(help.contains("--source-tree"));
    assert!(!help.contains("--debug"));
    assert!(
        String::from_utf8(ok(command(d.path(), &["--help"])).stdout)
            .unwrap()
            .contains("compiler")
    );
    ok(command(d.path(), &["help", "compiler", "build"]));
    fail(
        command(d.path(), &["compiler", "build", "--profile", "debug"]),
        "unknown option",
    );
    fail(
        command(
            d.path(),
            &["build", "main.nk", "--compiler-profile", "browser"],
        ),
        "option --compiler-profile",
    );
}

#[test]
fn invalid_compiler_options_fail_before_execution() {
    let d = tempfile::tempdir().unwrap();
    fail(command(d.path(), &["compiler", "build"]), "--source-tree");
    fail(
        command(
            d.path(),
            &["compiler", "build", "--compiler-profile", "debug"],
        ),
        "compiler profile",
    );
    fail(
        command(
            d.path(),
            &[
                "compiler",
                "build",
                "--feature",
                "wasi-p1",
                "--no-feature",
                "wasi-p1",
            ],
        ),
        "conflicting compiler feature",
    );
    fail(
        command(
            d.path(),
            &["compiler", "build", "--source-revision", "HEAD"],
        ),
        "exact lowercase",
    );
    fail(
        command(
            d.path(),
            &["compiler", "build", "--compiler-command-sha256", "bad"],
        ),
        "64 lowercase",
    );
    fail(
        command(d.path(), &["compiler", "build", "--timeout", "0"]),
        "timeout",
    );
}

#[test]
fn explicit_trusted_checkout_preserves_caller_paths_and_feature_selection() {
    let d = tempfile::tempdir().unwrap();
    let (root, revision) = fixture(d.path());
    fs::write(
        root.join("tools/pathlib.py"),
        "raise RuntimeError('untracked module must not load')",
    )
    .unwrap();
    fs::write(d.path().join("trusted command.wasm"), b"dispatch fixture").unwrap();
    let args = [
        "compiler",
        "build",
        "--source-tree",
        root.to_str().unwrap(),
        "--source-revision",
        &revision,
        "--compiler-command",
        "trusted command.wasm",
        "--compiler-command-sha256",
        SHA,
        "--compiler-profile",
        "browser",
        "--feature",
        "wasi-p3",
        "--no-feature",
        "wasi-p1",
        "-o",
        "result.wasm",
        "--manifest",
        "result.json",
    ];
    ok(command(d.path(), &args));
    assert_eq!(
        fs::read(d.path().join("result.wasm")).unwrap(),
        b"dispatch fixture only"
    );
    let manifest = fs::read_to_string(d.path().join("result.json")).unwrap();
    assert!(manifest.contains("--compiler-profile\nbrowser"));
    assert!(manifest.contains("--feature\nwasi-p3"));
    assert!(manifest.contains("--no-feature\nwasi-p1"));
    assert!(manifest.contains(&format!("--source-revision\n{revision}")));
    assert!(manifest.contains(&format!(
        "--output\n{}",
        d.path().join("result.wasm").display()
    )));
    assert!(!command(d.path(), &args).status.success());
    assert_eq!(
        fs::read(d.path().join("result.wasm")).unwrap(),
        b"dispatch fixture only"
    );
}

#[test]
fn untracked_or_changed_helper_is_not_executed() {
    let d = tempfile::tempdir().unwrap();
    let (root, revision) = fixture(d.path());
    fs::write(d.path().join("trusted.wasm"), b"dispatch fixture").unwrap();
    let args = [
        "compiler",
        "build",
        "--source-tree",
        root.to_str().unwrap(),
        "--source-revision",
        &revision,
        "--compiler-command",
        "trusted.wasm",
        "--compiler-command-sha256",
        SHA,
        "--output",
        "result.wasm",
        "--manifest",
        "result.json",
    ];
    fs::write(root.join("tools/compiler_features.py"), "# changed").unwrap();
    fail(command(d.path(), &args), "differs from tracked HEAD");
    assert!(!d.path().join("result.wasm").exists());
    fs::remove_file(root.join("tools/compiler_features.py")).unwrap();
    fail(command(d.path(), &args), "compiler build helper");
    assert!(!d.path().join("result.json").exists());
}

#[test]
fn unavailable_checkout_reports_real_blocker() {
    let d = tempfile::tempdir().unwrap();
    fail(
        command(
            d.path(),
            &[
                "compiler",
                "build",
                "--source-tree",
                "missing",
                "--source-revision",
                REV,
                "--compiler-command",
                "missing.wasm",
                "--compiler-command-sha256",
                SHA,
                "-o",
                "result.wasm",
                "--manifest",
                "result.json",
            ],
        ),
        "source tree",
    );
    assert!(!d.path().join("result.wasm").exists());
}

#[cfg(unix)]
#[test]
fn unavailable_python_does_not_claim_a_build() {
    let d = tempfile::tempdir().unwrap();
    let (root, revision) = fixture(d.path());
    fs::write(d.path().join("trusted.wasm"), b"dispatch fixture").unwrap();
    // Keep Git available, but remove Python from PATH for this invocation.
    let git_path =
        String::from_utf8(ok(Command::new("which").arg("git").output().unwrap()).stdout).unwrap();
    let bin = d.path().join("only-git");
    fs::create_dir(&bin).unwrap();
    std::os::unix::fs::symlink(git_path.trim(), bin.join("git")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_natk"))
        .current_dir(d.path())
        .env("PATH", &bin)
        .args([
            "compiler",
            "build",
            "--source-tree",
            root.to_str().unwrap(),
            "--source-revision",
            &revision,
            "--compiler-command",
            "trusted.wasm",
            "--compiler-command-sha256",
            SHA,
            "--output",
            "result.wasm",
            "--manifest",
            "result.json",
        ])
        .output()
        .unwrap();
    fail(output, "cannot start Python 3 compiler build helper");
    assert!(!d.path().join("result.wasm").exists());
    assert!(!d.path().join("result.json").exists());
}

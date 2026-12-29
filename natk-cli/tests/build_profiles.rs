use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use wasmparser::{Operator, Parser, Payload};

const SOURCE: &str = "fn dead()->u64{return 17;}fn answer()->u64{return 20+22;}fn main()->u64{if true{return answer();}else{return 1/0;}}";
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
fn fixture(dir: &Path) {
    fs::write(dir.join("main.nk"), SOURCE).unwrap();
}
fn signals(bytes: &[u8]) -> (usize, usize) {
    wasmparser::Validator::new().validate_all(bytes).unwrap();
    let mut calls = 0;
    let mut functions = 0;
    for p in Parser::new(0).parse_all(bytes) {
        if let Payload::CodeSectionEntry(body) = p.unwrap() {
            functions += 1;
            calls += body
                .get_operators_reader()
                .unwrap()
                .into_iter()
                .filter(|o| matches!(o, Ok(Operator::Call { .. })))
                .count();
        }
    }
    (functions, calls)
}
#[test]
fn profiles_build_and_run_real_different_wasm() {
    let d = tempfile::tempdir().unwrap();
    fixture(d.path());
    ok(command(
        d.path(),
        &["build", "main.nk", "-o", "default.wasm"],
    ));
    ok(command(
        d.path(),
        &["build", "main.nk", "--release", "-o", "release.wasm"],
    ));
    ok(command(
        d.path(),
        &["build", "main.nk", "--profile", "debug", "-o", "debug.wasm"],
    ));
    let default = fs::read(d.path().join("default.wasm")).unwrap();
    let release = fs::read(d.path().join("release.wasm")).unwrap();
    let debug = fs::read(d.path().join("debug.wasm")).unwrap();
    assert_eq!(default, release);
    assert_eq!(signals(&release), (1, 0));
    assert_eq!(signals(&debug), (3, 1));
    assert!(debug.len() > release.len());
    assert_eq!(
        ok(command(d.path(), &["run", "main.nk", "--debug"])).stdout,
        b"42\n"
    );
    assert_eq!(
        ok(command(d.path(), &["run", "main.nk", "-r"])).stdout,
        b"42\n"
    );
    let w = ok(command(
        d.path(),
        &["expand", "main.nk", "--wat", "--debug"],
    ));
    assert!(String::from_utf8_lossy(&w.stdout).contains("call "));
}
#[test]
fn profiles_in_manifest_and_explicit_override() {
    let d = tempfile::tempdir().unwrap();
    fs::create_dir(d.path().join("src")).unwrap();
    fs::write(d.path().join("src/main.nk"), SOURCE).unwrap();
    fs::write(d.path().join("natk.toml"), "[package]\nname='demo'\nversion='0.1.0'\n[build]\ntarget='core-memoryless'\nprofile='debug'\n").unwrap();
    ok(command(d.path(), &["build", "-o", "debug.wasm"]));
    ok(command(
        d.path(),
        &["build", "--release", "-o", "release.wasm"],
    ));
    assert_eq!(
        signals(&fs::read(d.path().join("debug.wasm")).unwrap()),
        (3, 1)
    );
    assert_eq!(
        signals(&fs::read(d.path().join("release.wasm")).unwrap()),
        (1, 0)
    );
}
#[test]
fn profile_flags_and_requirements_fail_closed() {
    let d = tempfile::tempdir().unwrap();
    fixture(d.path());
    fail(
        command(
            d.path(),
            &["build", "main.nk", "--release", "--debug", "-o", "bad.wasm"],
        ),
        "duplicate option",
    );
    fail(
        command(
            d.path(),
            &["build", "main.nk", "--profile", "speed", "-o", "bad.wasm"],
        ),
        "profile",
    );
    assert!(!d.path().join("bad.wasm").exists());
    let required = "#[require_eliminated(computation)] fn main()->u64{return 20+22;}";
    fs::write(d.path().join("main.nk"), required).unwrap();
    ok(command(d.path(), &["verify", "main.nk", "--release"]));
    fail(
        command(d.path(), &["check", "main.nk", "--debug"]),
        "computation",
    );
    for target in ["wasi-p1", "wasi-p2", "wasi-p3"] {
        fail(
            command(
                d.path(),
                &[
                    "build", "main.nk", "--target", target, "--debug", "-o", "bad.wasm",
                ],
            ),
            "debug profile",
        );
        assert!(!d.path().join("bad.wasm").exists());
    }
}

#[test]
fn default_paths_and_debug_scaffold_are_independent() {
    let d = tempfile::tempdir().unwrap();
    fixture(d.path());
    ok(command(d.path(), &["build", "main.nk", "--debug"]));
    ok(command(d.path(), &["build", "main.nk", "--release"]));
    assert_eq!(
        signals(&fs::read(d.path().join("main.debug.wasm")).unwrap()),
        (3, 1)
    );
    assert_eq!(
        signals(&fs::read(d.path().join("main.wasm")).unwrap()),
        (1, 0)
    );

    ok(command(d.path(), &["new", "debug-project", "--debug"]));
    let new = d.path().join("debug-project");
    assert!(
        fs::read_to_string(new.join("natk.toml"))
            .unwrap()
            .contains("profile = \"debug\"")
    );
    assert_eq!(ok(command(&new, &["run"])).stdout, b"42\n");
    ok(command(&new, &["build"]));
    assert!(new.join("src/main.debug.wasm").is_file());
    fail(
        command(
            d.path(),
            &["new", "bad-target", "--target", "wasi-p1", "--debug"],
        ),
        "debug profile",
    );
    assert!(!d.path().join("bad-target").exists());
}

#[test]
fn lowered_report_uses_selected_profile_and_rejects_unsupported_target() {
    let d = tempfile::tempdir().unwrap();
    fs::write(
        d.path().join("main.nk"),
        "fn main()->u64{return match 6{0..=4|6=>42,_=>1/0};}",
    )
    .unwrap();
    for profile in ["--debug", "--release"] {
        let out = ok(command(
            d.path(),
            &["expand", "main.nk", "--stage", "lowered", profile],
        ));
        assert!(String::from_utf8_lossy(&out.stdout).contains("finite_dispatch"));
        assert_eq!(
            ok(command(d.path(), &["run", "main.nk", profile])).stdout,
            b"42\n"
        );
    }
    fail(
        command(
            d.path(),
            &[
                "expand", "main.nk", "--stage", "lowered", "--debug", "--target", "wasi-p1",
            ],
        ),
        "debug profile",
    );
}

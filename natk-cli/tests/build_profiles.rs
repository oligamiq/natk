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
            "explicit single stdout async command subset",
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
    for target in ["wasi-p1", "wasi-p2", "wasi-p3"] {
        let project = format!("{target}-debug");
        ok(command(
            d.path(),
            &["new", &project, "--target", target, "--debug"],
        ));
        let new = d.path().join(project);
        let manifest = fs::read_to_string(new.join("natk.toml")).unwrap();
        assert!(manifest.contains("profile = \"debug\""));
        assert!(manifest.contains(&format!("target = \"{target}\"")));
        ok(command(&new, &["build"]));
        assert!(new.join("src/main.debug.wasm").is_file());
        assert_eq!(ok(command(&new, &["run"])).stdout, b"Hello, world!\n");
    }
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
        "explicit single stdout async command subset",
    );
}

const WASI_POLICY_SOURCE: &str = r#"
resource Cap;
#[noncopy] #[try(Good,Bad)] enum Open{Bad(u64),Good(Cap)}
#[try(Good,Bad)] enum Result{Bad(u64),Good}
#[host(stdout_open)] extern fn get()->Open;
fn portion(offset:u64,total:u64)->u64{
 let b:bool=false&&true;let unused:u64=1+1;
 if offset>=5{return 0;}if offset>=4{return 1;}return 1+1;
}
#[host(stdout_transfer,portion)] extern async fn transfer(out:Cap,text:str16)->Result;
async fn main()->Result{let cap=get()?;return await transfer(cap,"abcde");}
"#;

fn policy_signals(bytes: &[u8]) -> Vec<(usize, usize)> {
    wasmparser::Validator::new().validate_all(bytes).unwrap();
    Parser::new(0)
        .parse_all(bytes)
        .filter_map(|p| {
            let Payload::CodeSectionEntry(b) = p.unwrap() else {
                return None;
            };
            let mut additions = 0;
            let mut branches = 0;
            for op in b.get_operators_reader().unwrap() {
                match op.unwrap() {
                    Operator::I64Add => additions += 1,
                    Operator::If { .. } => branches += 1,
                    _ => {}
                }
            }
            Some((additions, branches))
        })
        .collect()
}

#[test]
fn terminal_io_policy_profiles_emit_genuine_different_verified_wasm() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("main.nk"), WASI_POLICY_SOURCE).unwrap();
    for target in ["core-memoryless", "wasi-p1", "wasi-p2", "wasi-p3"] {
        let release = format!("{target}.release.wasm");
        let debug = format!("{target}.debug.wasm");
        ok(command(
            d.path(),
            &["build", "main.nk", "--target", target, "-o", &release],
        ));
        ok(command(
            d.path(),
            &[
                "build",
                "main.nk",
                "--target",
                target,
                "--profile",
                "debug",
                "-o",
                &debug,
            ],
        ));
        let r = fs::read(d.path().join(release)).unwrap();
        let b = fs::read(d.path().join(debug)).unwrap();
        assert_ne!(r, b);
        assert!(b.len() > r.len());
        let r = policy_signals(&r);
        let b = policy_signals(&b);
        assert_eq!(r.len(), b.len());
        let changed = r.iter().zip(&b).filter(|(a, b)| a != b).collect::<Vec<_>>();
        assert_eq!(changed.len(), 1, "actual source policy body alone changes");
        assert!(changed[0].1.0 > changed[0].0.0 && changed[0].1.1 > changed[0].0.1);
    }
}

#[test]
fn terminal_io_profiles_run_expand_check_verify_and_file_authority() {
    let d = tempfile::tempdir().unwrap();
    for target in ["core-memoryless", "wasi-p1", "wasi-p2", "wasi-p3"] {
        for profile in ["--release", "--debug"] {
            fs::write(d.path().join("main.nk"), WASI_POLICY_SOURCE).unwrap();
            assert_eq!(
                ok(command(
                    d.path(),
                    &["run", "main.nk", "--target", target, profile]
                ))
                .stdout,
                b"abcde"
            );
            for action in ["check", "verify"] {
                ok(command(
                    d.path(),
                    &[action, "main.nk", "--target", target, profile],
                ));
            }
            let lowered = ok(command(
                d.path(),
                &[
                    "expand", "main.nk", "--stage", "lowered", "--target", target, profile,
                ],
            ));
            let lowered = String::from_utf8(lowered.stdout).unwrap();
            assert!(lowered.contains("effect_plan") && lowered.contains("transfer_owner bytes=5"));
            let wat = ok(command(
                d.path(),
                &[
                    "expand", "main.nk", "--stage", "wasm", "--target", target, profile,
                ],
            ));
            let artifact = format!("{target}-{profile}.wasm");
            ok(command(
                d.path(),
                &[
                    "build", "main.nk", "--target", target, profile, "-o", &artifact,
                ],
            ));
            let expected =
                wasmprinter::print_bytes(fs::read(d.path().join(artifact)).unwrap()).unwrap();
            assert_eq!(String::from_utf8(wat.stdout).unwrap(), expected);
            let stop =
                WASI_POLICY_SOURCE.replace("if offset>=5{return 0;}", "if offset>=2{return 100;}");
            fs::write(d.path().join("main.nk"), stop).unwrap();
            let failed = command(d.path(), &["run", "main.nk", "--target", target, profile]);
            assert!(!failed.status.success(), "{target} {profile}");
            assert_eq!(failed.stdout, b"ab");
            let overflow =
                WASI_POLICY_SOURCE.replace("return 1+1;", "return 18446744073709551615+1;");
            fs::write(d.path().join("main.nk"), overflow).unwrap();
            let failed = command(d.path(), &["run", "main.nk", "--target", target, profile]);
            assert!(!failed.status.success(), "{target} {profile}");
            assert!(failed.stdout.is_empty());
            fs::write(
                d.path().join("main.nk"),
                include_str!("../../examples/codes/hello-file.nk"),
            )
            .unwrap();
            fail(
                command(
                    d.path(),
                    &[
                        "run",
                        "main.nk",
                        "--target",
                        target,
                        profile,
                        "--permission-policy",
                        "strict",
                    ],
                ),
                "provide --dir",
            );
            assert!(!d.path().join("output.txt").exists());
            let path = d.path().join(format!("{target}-{profile}"));
            fs::create_dir(&path).unwrap();
            let args = [
                "run",
                "main.nk",
                "--target",
                target,
                profile,
                "--dir",
                path.to_str().unwrap(),
            ];
            assert!(ok(command(d.path(), &args)).stdout.is_empty());
            assert_eq!(
                fs::read(path.join("output.txt")).unwrap(),
                b"Hello, world!\n"
            );
            let failed = command(d.path(), &args);
            assert!(!failed.status.success());
            assert_eq!(
                fs::read(path.join("output.txt")).unwrap(),
                b"Hello, world!\n"
            );
            // The same checked custom policy also executes against a real
            // explicitly acquired file capability, not only stdout.
            let custom_file = WASI_POLICY_SOURCE
                .replace(
                    "#[host(stdout_open)] extern fn get()->Open;",
                    "#[host(file_create)] extern fn get(path:str16)->Open;",
                )
                .replace("let cap=get()?;", "let cap=get(\"policy.txt\")?;");
            fs::write(d.path().join("main.nk"), &custom_file).unwrap();
            assert!(ok(command(d.path(), &args)).stdout.is_empty());
            assert_eq!(fs::read(path.join("policy.txt")).unwrap(), b"abcde");
            let failed = command(d.path(), &args);
            assert!(!failed.status.success());
            assert_eq!(fs::read(path.join("policy.txt")).unwrap(), b"abcde");
            let hard = custom_file.replace("async fn main", "#[require(no_alloc)] async fn main");
            fs::write(d.path().join("main.nk"), hard).unwrap();
            let forbidden = format!("{target}-{profile}-forbidden.wasm");
            fail(
                command(
                    d.path(),
                    &[
                        "build", "main.nk", "--target", target, profile, "-o", &forbidden,
                    ],
                ),
                "no_alloc",
            );
            assert!(!d.path().join(forbidden).exists());
        }
    }
}

#[test]
fn expand_rejects_unbound_selector_and_reports_real_checked_field_operations() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("main.nk"), "fn main()->u64{return .value;}").unwrap();
    // expand currently validates the source before any representation,
    // including AST: a parsed selector is not yet a valid operation.
    for stage in ["ast", "lowered"] {
        fail(command(d.path(), &["expand", "main.nk", "--stage", stage]), "typed field operation");
    }
    fs::write(
        d.path().join("main.nk"),
        field_selector_cases::FIELDS,
    ).unwrap();
    let ast = ok(command(d.path(), &["expand", "main.nk", "--stage", "ast"]));
    assert!(String::from_utf8_lossy(&ast.stdout).contains("Member"));
    let lowered = ok(command(d.path(), &["expand", "main.nk", "--stage", "lowered", "--debug"]));
    let text = String::from_utf8_lossy(&lowered.stdout);
    assert!(text.contains("field_write A [") && text.contains(".value ordinal=1 lane_offset=2 value=bool"), "{text}");
    assert_eq!(ok(command(d.path(), &["run", "main.nk", "--debug"])).stdout, b"42\n");
}

#[path = "../../natk-core/tests/support/field_selector_cases.rs"]
#[allow(dead_code)]
mod field_selector_cases;

#[path = "../../natk-core/tests/support/receiver_cases.rs"]
#[allow(dead_code)]
mod receiver_cases;

#[test]
fn expand_resolved_generic_receiver_has_actual_owner_parameter_and_calls() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("main.nk"), receiver_cases::DEMAND_CHAIN).unwrap();
    let ast = ok(command(d.path(), &["expand", "main.nk", "--stage", "ast"]));
    assert!(String::from_utf8_lossy(&ast.stdout).contains("Member"));
    let lowered = ok(command(d.path(), &["expand", "main.nk", "--stage", "lowered", "--debug"]));
    let text = String::from_utf8_lossy(&lowered.stdout);
    assert!(text.contains("parameter self: value") && text.contains("call ") && text.contains("replace") && text.contains("get"), "{text}");
    assert_eq!(ok(command(d.path(), &["run", "main.nk", "--debug"])).stdout, b"42\n");
}

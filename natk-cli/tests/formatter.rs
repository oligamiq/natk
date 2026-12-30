use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn fmt(path: &Path, check: bool) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_natk"));
    cmd.arg("fmt").arg(path);
    if check {
        cmd.arg("--check");
    }
    cmd.output().unwrap()
}

#[test]
fn explicit_file_check_format_and_idempotence() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("unformatted with space.nk");
    let original = "fn main()->u64{return 1+2;}";
    fs::write(&p, original).unwrap();
    let check = fmt(&p, true);
    assert_eq!(
        check.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    assert_eq!(fs::read_to_string(&p).unwrap(), original);
    let write = fmt(&p, false);
    assert!(
        write.status.success(),
        "{}",
        String::from_utf8_lossy(&write.stderr)
    );
    let expected = "fn main() -> u64 {\n    return 1 + 2;\n}\n";
    assert_eq!(fs::read_to_string(&p).unwrap(), expected);
    assert!(fmt(&p, true).status.success());
    assert!(fmt(&p, false).status.success());
    assert_eq!(fs::read_to_string(&p).unwrap(), expected);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}
#[test]
fn invalid_source_is_not_overwritten() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("bad.nk");
    let original = "fn main()->u64{ return";
    fs::write(&p, original).unwrap();
    assert!(!fmt(&p, false).status.success());
    assert_eq!(fs::read_to_string(&p).unwrap(), original);
}
#[cfg(unix)]
#[test]
fn symlinks_are_never_followed_and_mode_is_preserved() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("real.nk");
    fs::write(&p, "fn main()->u64{return 1;}").unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o640)).unwrap();
    let link = d.path().join("link.nk");
    symlink(&p, &link).unwrap();
    assert!(!fmt(&link, false).status.success());
    assert_eq!(fs::read_to_string(&p).unwrap(), "fn main()->u64{return 1;}");
    assert!(fmt(&p, false).status.success());
    assert_eq!(
        fs::metadata(&p).unwrap().permissions().mode() & 0o777,
        0o640
    );
}

#[test]
fn project_default_only_formats_main_and_never_executes() {
    let d = tempfile::tempdir().unwrap();
    let project = d.path().join("example");
    let cmd = Command::new(env!("CARGO_BIN_EXE_natk"))
        .arg("new")
        .arg(&project)
        .output()
        .unwrap();
    assert!(
        cmd.status.success(),
        "{}",
        String::from_utf8_lossy(&cmd.stderr)
    );
    let main = project.join("src/main.nk");
    let other = project.join("src/unrelated.nk");
    fs::write(&main, "fn main()->u64{return 12/0;}").unwrap();
    fs::write(&other, "fn unrelated()->u64{return 4;}").unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_natk"))
        .current_dir(&project)
        .arg("fmt")
        .output()
        .unwrap();
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
    assert_eq!(
        fs::read_to_string(&main).unwrap(),
        "fn main() -> u64 {\n    return 12 / 0;\n}\n"
    );
    assert_eq!(
        fs::read_to_string(&other).unwrap(),
        "fn unrelated()->u64{return 4;}"
    );
}
#[cfg(unix)]
#[test]
fn readonly_and_hardlink_remain_unchanged() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("readonly.nk");
    let original = "fn main()->u64{return 42;}";
    fs::write(&p, original).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o440)).unwrap();
    assert!(!fmt(&p, false).status.success());
    assert_eq!(fs::read_to_string(&p).unwrap(), original);
    fs::set_permissions(&p, fs::Permissions::from_mode(0o640)).unwrap();
    let second = d.path().join("second.nk");
    fs::hard_link(&p, &second).unwrap();
    assert!(!fmt(&p, false).status.success());
    assert_eq!(fs::read_to_string(&second).unwrap(), original);
}

#[test]
fn formatted_generic_program_still_executes_identically() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("generic.nk");
    fs::write(
        &path,
        "fn id<T>(x:T)->T{return x;}fn main()->u64{return id<u64>(42);}",
    )
    .unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_natk"))
            .arg("run")
            .arg(&path)
            .output()
            .unwrap()
    };
    let before = run();
    assert!(
        before.status.success(),
        "{}",
        String::from_utf8_lossy(&before.stderr)
    );
    assert_eq!(before.stdout, b"42\n");
    assert!(fmt(&path, false).status.success());
    let formatted = fs::read_to_string(&path).unwrap();
    let after = run();
    assert!(
        after.status.success(),
        "{formatted}\n{}",
        String::from_utf8_lossy(&after.stderr)
    );
    assert_eq!(after.stdout, before.stdout);
    assert!(formatted.contains("fn id<T>(x: T) -> T"));
    assert!(formatted.contains("return id<u64>(42);"));
    assert!(fmt(&path, true).status.success());
}

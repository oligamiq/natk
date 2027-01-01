//! Compiler self-build is intentionally separate from compiling user programs.
//! Only an explicitly trusted Git checkout and pinned compiler command are used.
use super::{RunResult, failure, set_once, usage, value};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

pub(super) const HELP: &str = "Build a Natk compiler artifact from its pinned source

Usage: natk compiler build [options]

Options:
  --source-tree <checkout>              Explicit trusted Natk Git checkout root
  --source-revision <commit>            Exact 40-digit source commit
  --compiler-command <file>             Verified full compiler P2 command Wasm
  --compiler-command-sha256 <digest>    Exact SHA256 of that command
  --compiler-profile <profile>          full (default), browser (Core only)
  --feature <name>                      Enable a compiler feature (repeatable)
  --no-feature <name>                   Disable a compiler feature (repeatable)
  -o, --output <new-file.wasm>          Built raw compiler Wasm
  --manifest <new-file.json>            Deterministic source and artifact hashes
  --timeout <seconds>                   Positive build timeout (default 300)
  -h, --help                            Show this help

WASI target features: wasi-p1, wasi-p2, wasi-p3. Core is mandatory.
This is compiler construction, not the application compilation profile.
Requires a trusted checkout with the committed build helper, Git, Python 3,
Wasmtime and wasm-tools installed. No source checkout or compiler is inferred
or downloaded. Existing outputs are not overwritten. The bounded stage-0
composition is not general Natk language conditional compilation.";

const HELPERS: &[&str] = &[
    "build_compiler_variant.py",
    "bundle_compiler_features.py",
    "compiler_feature_overlay.py",
    "compiler_features.py",
    "bundle_bootstrap.py",
    "package_native_compiler_p2.py",
];

#[derive(Default)]
struct Options {
    source_tree: Option<PathBuf>,
    revision: Option<String>,
    compiler_command: Option<PathBuf>,
    command_digest: Option<String>,
    profile: Option<String>,
    enable: BTreeSet<String>,
    disable: BTreeSet<String>,
    output: Option<PathBuf>,
    manifest: Option<PathBuf>,
    timeout: Option<u32>,
}

fn text(args: &mut impl Iterator<Item = OsString>, flag: &str) -> RunResult<String> {
    value(args, flag)?
        .into_string()
        .map_err(|_| usage(format!("{flag} requires UTF-8 text")))
}

fn exact_hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn feature(value: String) -> RunResult<String> {
    if value
        .as_bytes()
        .first()
        .is_none_or(|b| !b.is_ascii_lowercase())
        || !value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(usage(format!("invalid compiler feature {value:?}")));
    }
    Ok(value)
}

fn parse(mut args: impl Iterator<Item = OsString>) -> RunResult<Options> {
    let mut opts = Options::default();
    while let Some(arg) = args.next() {
        let flag = arg
            .to_str()
            .ok_or_else(|| usage("compiler build option must be UTF-8"))?;
        match flag {
            "--source-tree" => {
                set_once(&mut opts.source_tree, value(&mut args, flag)?.into(), flag)?
            }
            "--source-revision" => {
                let revision = text(&mut args, flag)?;
                if !exact_hex(&revision, 40) {
                    return Err(usage(
                        "source revision requires exact lowercase 40-digit Git commit",
                    ));
                }
                set_once(&mut opts.revision, revision, flag)?;
            }
            "--compiler-command" => set_once(
                &mut opts.compiler_command,
                value(&mut args, flag)?.into(),
                flag,
            )?,
            "--compiler-command-sha256" => {
                let digest = text(&mut args, flag)?;
                if !exact_hex(&digest, 64) {
                    return Err(usage(
                        "compiler command SHA256 requires 64 lowercase hex digits",
                    ));
                }
                set_once(&mut opts.command_digest, digest, flag)?;
            }
            "--compiler-profile" => {
                let profile = text(&mut args, flag)?;
                if !matches!(profile.as_str(), "full" | "browser") {
                    return Err(usage(format!(
                        "unsupported compiler profile {profile:?}; expected full or browser"
                    )));
                }
                set_once(&mut opts.profile, profile, flag)?;
            }
            "--feature" => {
                opts.enable.insert(feature(text(&mut args, flag)?)?);
            }
            "--no-feature" => {
                opts.disable.insert(feature(text(&mut args, flag)?)?);
            }
            "-o" | "--output" => {
                set_once(&mut opts.output, value(&mut args, flag)?.into(), "--output")?
            }
            "--manifest" => set_once(&mut opts.manifest, value(&mut args, flag)?.into(), flag)?,
            "--timeout" => {
                let timeout = text(&mut args, flag)?
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (1..=3600).contains(n))
                    .ok_or_else(|| usage("compiler build timeout must be 1 to 3600 seconds"))?;
                set_once(&mut opts.timeout, timeout, flag)?;
            }
            _ => return Err(usage(format!("unknown option {flag}"))),
        }
    }
    if let Some(conflict) = opts.enable.intersection(&opts.disable).next() {
        return Err(usage(format!("conflicting compiler feature {conflict}")));
    }
    Ok(opts)
}

fn required<T>(value: Option<T>, flag: &str) -> RunResult<T> {
    value.ok_or_else(|| usage(format!("compiler build requires {flag}")))
}

fn absolute(path: PathBuf) -> RunResult<PathBuf> {
    std::path::absolute(path).map_err(|e| failure(format!("cannot resolve caller path: {e}")))
}

// An explicit source tree is never redirected by ambient Git checkout/index
// state. Apply the same environment scrub to the Python helper's Git calls.
fn clean_git_environment(command: &mut Command) {
    for variable in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_CONFIG_COUNT",
        "GIT_CONFIG_PARAMETERS",
    ] {
        command.env_remove(variable);
    }
}

fn git(root: &Path, args: &[&str]) -> RunResult<Output> {
    let mut command = Command::new("git");
    clean_git_environment(&mut command);
    command
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|e| {
            failure(format!(
                "cannot start Git for the compiler source tree: {e}"
            ))
        })
}

fn checked_git(root: &Path, args: &[&str], purpose: &str) -> RunResult<Vec<u8>> {
    let result = git(root, args)?;
    if !result.status.success() {
        return Err(failure(format!(
            "{purpose}: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        )));
    }
    Ok(result.stdout)
}

fn checkout(path: PathBuf, revision: &str) -> RunResult<PathBuf> {
    let root = fs::canonicalize(path)
        .map_err(|e| failure(format!("cannot access compiler source tree: {e}")))?;
    if !root.is_dir() {
        return Err(failure(
            "compiler source tree must be a Git checkout directory",
        ));
    }
    let reported = checked_git(
        &root,
        &["rev-parse", "--show-toplevel"],
        "compiler source tree is not a Git checkout",
    )?;
    let reported = String::from_utf8(reported)
        .map_err(|_| failure("compiler source tree Git path is not UTF-8"))?;
    let reported = fs::canonicalize(reported.trim_end_matches(['\r', '\n']))
        .map_err(|e| failure(format!("cannot resolve Git source tree root: {e}")))?;
    if root != reported {
        return Err(failure("source tree must be the exact Git checkout root"));
    }
    let kind = checked_git(
        &root,
        &["cat-file", "-t", revision],
        "compiler source revision is not available in the checkout",
    )?;
    if !matches!(kind.as_slice(), b"commit\n" | b"commit\r\n") {
        return Err(failure(
            "compiler source revision does not identify a Git commit",
        ));
    }
    Ok(root)
}

// Execute only exact committed helper bytes from an owned private directory.
// No untracked modules, stale Python bytecode, or modified checkout scripts
// can enter this helper's import directory. The compiler source itself is
// independently read by exact revision through the explicit checkout root.
fn copy_helpers(root: &Path, destination: &Path) -> RunResult<PathBuf> {
    let tools = destination.join("tools");
    fs::create_dir(&tools)
        .map_err(|e| failure(format!("cannot prepare compiler build helper: {e}")))?;
    let head = checked_git(
        root,
        &["rev-parse", "HEAD"],
        "cannot identify committed build helper",
    )?;
    let head =
        String::from_utf8(head).map_err(|_| failure("compiler build helper HEAD is not UTF-8"))?;
    let head = head.trim_end_matches(['\r', '\n']);
    if !exact_hex(head, 40) {
        return Err(failure(
            "compiler build helper HEAD is not an exact Git commit",
        ));
    }
    for name in HELPERS {
        let file = root.join("tools").join(name);
        let metadata = fs::symlink_metadata(&file)
            .map_err(|e| failure(format!("missing compiler build helper {name}: {e}")))?;
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(failure(format!(
                "compiler build helper {name} must be a regular file"
            )));
        }
        let source = fs::read(&file)
            .map_err(|e| failure(format!("cannot read compiler build helper {name}: {e}")))?;
        let object = format!("{head}:tools/{name}");
        let tracked = checked_git(
            root,
            &["show", &object],
            "compiler build helper is not tracked",
        )?;
        if tracked != source {
            return Err(failure(format!(
                "compiler build helper {name} differs from tracked HEAD"
            )));
        }
        fs::write(tools.join(name), tracked).map_err(|e| {
            failure(format!(
                "cannot prepare exact compiler build helper {name}: {e}"
            ))
        })?;
    }
    Ok(tools.join("build_compiler_variant.py"))
}

fn new_output(path: PathBuf) -> RunResult<PathBuf> {
    let path = absolute(path)?;
    match fs::symlink_metadata(&path) {
        Ok(_) => {
            return Err(failure(format!(
                "output already exists: {}",
                path.display()
            )));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => {
            return Err(failure(format!(
                "cannot inspect output {}: {e}",
                path.display()
            )));
        }
    }
    Ok(path)
}

fn build(options: Options) -> RunResult<i32> {
    let tree = required(options.source_tree, "--source-tree")?;
    let revision = required(options.revision, "--source-revision")?;
    let compiler = absolute(required(options.compiler_command, "--compiler-command")?)?;
    let digest = required(options.command_digest, "--compiler-command-sha256")?;
    let output = new_output(required(options.output, "--output")?)?;
    let manifest = new_output(required(options.manifest, "--manifest")?)?;
    let root = checkout(tree, &revision)?;
    if !compiler.is_file() {
        return Err(failure(format!(
            "compiler command is not an available file: {}",
            compiler.display()
        )));
    }
    if output == manifest {
        return Err(usage("artifact output and manifest must be distinct"));
    }
    let private = tempfile::Builder::new()
        .prefix("natk-compiler-helper.")
        .tempdir()
        .map_err(|e| failure(format!("cannot prepare trusted compiler helper: {e}")))?;
    let script = copy_helpers(&root, private.path())?;

    let python = if cfg!(windows) { "python" } else { "python3" };
    let mut command = Command::new(python);
    clean_git_environment(&mut command);
    command
        .args(["-E", "-s", "-B"])
        .arg(script)
        .arg("--source-tree")
        .arg(&root)
        .arg("--source-revision")
        .arg(&revision)
        .arg("--compiler-command")
        .arg(&compiler)
        .arg("--compiler-command-sha256")
        .arg(&digest)
        .arg("--compiler-profile")
        .arg(options.profile.as_deref().unwrap_or("full"))
        .arg("--output")
        .arg(output)
        .arg("--manifest")
        .arg(manifest)
        .arg("--timeout")
        .arg(options.timeout.unwrap_or(300).to_string());
    for name in options.enable {
        command.arg("--feature").arg(name);
    }
    for name in options.disable {
        command.arg("--no-feature").arg(name);
    }
    let status = command.status().map_err(|e| {
        failure(format!(
            "cannot start Python 3 compiler build helper ({python}): {e}"
        ))
    })?;
    status
        .code()
        .ok_or_else(|| failure("compiler build helper was interrupted"))
}

pub(super) fn run(mut args: impl Iterator<Item = OsString>) -> RunResult<i32> {
    match args.next().as_deref().and_then(|s| s.to_str()) {
        Some("-h" | "--help") if args.next().is_none() => {
            println!("{HELP}");
            Ok(0)
        }
        Some("build") => {
            let mut args = args.peekable();
            if args.peek().is_some_and(|a| a == "-h" || a == "--help") {
                args.next();
                if args.next().is_some() {
                    return Err(usage("unexpected argument after help option"));
                }
                println!("{HELP}");
                Ok(0)
            } else {
                parse(args).and_then(build)
            }
        }
        _ => Err(usage("expected 'natk compiler build'")),
    }
}

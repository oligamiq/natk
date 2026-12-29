use super::{Mode, RunResult, Target, failure, parse_build_profile, set_once, usage, value};
use natk_core::BuildProfile;
use std::ffi::OsString;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub struct Project {
    pub source: PathBuf,
    pub target: Target,
    pub profile: BuildProfile,
    pub permission_strict: bool,
}

fn table<'a>(
    value: &'a toml::Value,
    section: &str,
) -> RunResult<&'a toml::map::Map<String, toml::Value>> {
    value
        .get(section)
        .and_then(toml::Value::as_table)
        .ok_or_else(|| {
            failure(format!(
                "Invalid manifest: missing or invalid [{section}] table"
            ))
        })
}
fn keys(table: &toml::map::Map<String, toml::Value>, allowed: &[&str]) -> RunResult<()> {
    for key in table.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(failure(format!("unsupported manifest key {key:?}")));
        }
    }
    Ok(())
}
fn string<'a>(table: &'a toml::map::Map<String, toml::Value>, key: &str) -> RunResult<&'a str> {
    table
        .get(key)
        .and_then(toml::Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            failure(format!(
                "Invalid manifest: {key} requires a nonempty string"
            ))
        })
}
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
fn local_file(root: &Path, path: &Path) -> RunResult<PathBuf> {
    let canonical = path
        .canonicalize()
        .map_err(|e| failure(format!("Cannot read {path:?}: {e}")))?;
    if !canonical.starts_with(root) || !canonical.is_file() {
        return Err(failure(format!(
            "Project path escapes the project or is not a file: {path:?}"
        )));
    }
    Ok(canonical)
}
pub fn discover() -> RunResult<Option<Project>> {
    let root = std::env::current_dir()
        .and_then(|p| p.canonicalize())
        .map_err(|e| failure(format!("Cannot determine project directory: {e}")))?;
    let path = root.join("natk.toml");
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(failure(format!("Cannot inspect manifest {path:?}: {e}"))),
        Ok(_) => {}
    }
    let manifest = local_file(&root, &path)?;
    let text = fs::read_to_string(&manifest)
        .map_err(|e| failure(format!("Cannot read manifest {manifest:?}: {e}")))?;
    let document: toml::Value = text
        .strip_prefix('\u{feff}')
        .unwrap_or(&text)
        .parse()
        .map_err(|e| failure(format!("Invalid manifest {manifest:?}: {e}")))?;
    keys(
        document
            .as_table()
            .ok_or_else(|| failure("Invalid manifest root"))?,
        &["package", "build", "run"],
    )?;
    let package = table(&document, "package")?;
    keys(package, &["name", "version"])?;
    if !valid_name(string(package, "name")?) {
        return Err(failure(
            "Invalid manifest: package name must contain only ASCII letters, digits, '-' or '_'",
        ));
    }
    // The package version is descriptive until package resolution is introduced.
    string(package, "version")?;
    let build = table(&document, "build")?;
    keys(build, &["target", "profile"])?;
    let target = Target::parse(string(build, "target")?)?;
    let profile = if build.contains_key("profile") {
        parse_build_profile(string(build, "profile")?)?
    } else {
        BuildProfile::Release
    };
    let permission_strict = if document.get("run").is_some() {
        let run = table(&document, "run")?;
        keys(run, &["permission-policy"])?;
        match string(run, "permission-policy")? {
            "warn" => false,
            "strict" => true,
            _ => {
                return Err(failure(
                    "Invalid manifest: permission-policy must be warn or strict",
                ));
            }
        }
    } else {
        false
    };
    let source = local_file(&root, &root.join("src/main.nk"))?;
    Ok(Some(Project {
        source,
        target,
        profile,
        permission_strict,
    }))
}
fn absent(path: &Path) -> RunResult<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(failure(format!("{path:?} already exists"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(failure(format!("Cannot inspect {path:?}: {e}"))),
    }
}
fn new_file(path: &Path, text: &str) -> RunResult<()> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|e| failure(format!("Cannot create {path:?}: {e}")))
}
pub fn create(mode: Mode, mut args: impl Iterator<Item = OsString>) -> RunResult<i32> {
    let mut path = None;
    let mut name = None;
    let mut target = None;
    let mut profile = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--name") => set_once(
                &mut name,
                value(&mut args, "--name")?
                    .into_string()
                    .map_err(|_| usage("package name must be UTF-8"))?,
                "--name",
            )?,
            Some("--target") => set_once(
                &mut target,
                Target::parse(
                    value(&mut args, "--target")?
                        .to_str()
                        .ok_or_else(|| usage("target must be UTF-8"))?,
                )?,
                "--target",
            )?,
            Some("--profile") => set_once(
                &mut profile,
                parse_build_profile(
                    value(&mut args, "--profile")?
                        .to_str()
                        .ok_or_else(|| usage("profile must be UTF-8"))?,
                )?,
                "--profile",
            )?,
            Some("--debug") => set_once(&mut profile, BuildProfile::Debug, "--profile")?,
            Some("--release" | "-r") => set_once(&mut profile, BuildProfile::Release, "--profile")?,
            Some(arg) if arg.starts_with('-') => {
                return Err(usage(format!("unknown option {arg}")));
            }
            _ => set_once(&mut path, PathBuf::from(arg), "project directory")?,
        }
    }
    let path = match path {
        Some(p) => p,
        None if mode == Mode::Init => PathBuf::from("."),
        None => return Err(usage("new requires an explicit project directory")),
    };
    let root = if mode == Mode::New {
        absent(&path)?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let parent = parent
            .canonicalize()
            .map_err(|e| failure(format!("Cannot resolve project parent: {e}")))?;
        let basename = path
            .file_name()
            .ok_or_else(|| usage("new requires a directory name"))?;
        parent.join(basename)
    } else {
        path.canonicalize()
            .map_err(|e| failure(format!("Cannot resolve project directory {path:?}: {e}")))?
    };
    if mode == Mode::Init && !root.is_dir() {
        return Err(usage("init requires an existing directory"));
    }
    let target = target.unwrap_or_default();
    let profile = profile.unwrap_or_default();
    if profile == BuildProfile::Debug && target != Target::Core {
        return Err(usage(format!(
            "debug profile unsupported for {}; select release explicitly",
            target.name()
        )));
    }
    let manifest = root.join("natk.toml");
    let src = root.join("src");
    let source = src.join("main.nk");
    absent(&manifest)?;
    // Do not follow an existing source-directory symlink during initialization.
    let create_src = match fs::symlink_metadata(&src) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => false,
        Ok(_) => {
            return Err(failure(format!(
                "Cannot initialize project: {src:?} is not a regular directory"
            )));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(e) => return Err(failure(format!("Cannot inspect {src:?}: {e}"))),
    };
    absent(&source)?;
    let name = name
        .or_else(|| root.file_name().and_then(|s| s.to_str()).map(str::to_owned))
        .filter(|n| valid_name(n))
        .ok_or_else(|| {
            usage(
                "package name must contain only ASCII letters, digits, '-' or '_'; specify --name",
            )
        })?;
    if mode == Mode::New {
        fs::create_dir(&root).map_err(|e| failure(format!("Cannot create {root:?}: {e}")))?;
    }
    if create_src {
        fs::create_dir(&src).map_err(|e| failure(format!("Cannot create {src:?}: {e}")))?;
    }
    // The stdlib stdout starter uses specialized release-only lowering.
    // A debug project starts with executable ordinary Core source instead.
    let starter = if profile == BuildProfile::Debug {
        "fn main() -> u64 { return 20 + 22; }\n"
    } else {
        include_str!("../../examples/codes/hello-world.nk")
    };
    new_file(&source, starter)?;
    new_file(
        &manifest,
        &format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n[build]\ntarget = \"{}\"\nprofile = \"{}\"\n",
            target.name(),
            profile.name()
        ),
    )?;
    println!("Created Natk project {}", root.display());
    Ok(0)
}

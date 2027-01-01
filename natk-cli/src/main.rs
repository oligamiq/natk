mod compiler_build;
mod format;
mod project;

use natk_core::{
    Artifact, BuildProfile, MAX_INPUT_BYTES, MAX_SOURCE_FILES, MAX_STORAGE_WORDS,
    OptimizationEvidence, OptimizationStatus, STANDARD_MODULES, SourceBinding, SourceModule, Value,
    WasiLegacyArtifact, WasiP3Artifact, compile_wasi_p1_with_modules_and_profile,
    compile_wasi_p2_with_modules_and_profile, compile_wasi_p3_with_modules_and_profile,
    compile_with_modules_and_profile, execute, execute_with_artifact_and_diagnostics,
    execute_with_filesystem_permission, execute_with_input, execute_with_input_and_storage,
    execute_with_source_files, execute_with_source_files_and_output, execute_with_storage,
    verify_artifact, verify_wasi_p1, verify_wasi_p2, verify_wasi_p3,
};
use std::{
    env,
    ffi::OsString,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, atomic::AtomicBool},
};

const TOP_HELP: &str = "Natk command-line interface

Usage: natk <command> [options]

Commands:
  run       Compile and execute a standalone Natk source file
  build     Compile a standalone Natk source file to Wasm
  compiler  Build the compiler itself from a pinned source revision
  check     Check source and compiler diagnostics without output
  verify    Validate the final artifact and show optimization proofs
  expand    Inspect the linked AST or final Wasm text
  fmt       Format a standalone Natk source file
  new       Create a Natk project in a new directory
  init      Initialize a Natk project in an existing directory

Options:
  -h, --help      Show this help
  -V, --version   Show the CLI version

Use natk <command> --help for command options.";
const RUN_HELP: &str = "Compile and execute a standalone Natk source file

Usage: natk run <source.nk> [options]

Options:
  --target <target>              core-memoryless (default), wasi-p1, wasi-p2, wasi-p3
  --profile <profile>            release (default) or debug
  --release, -r / --debug        Select release / debug artifact emission
  --dir <directory>              Explicit filesystem directory authorization
  --permission-policy <policy>   warn (default) or strict
  --module <path> <file.nk>      Explicit source module (repeatable)
  --optimization-report          Print verified optimization evidence and warnings
  --fuel <limit>                 Positive execution fuel limit
  --emit-wasm <new-file>          Also save the compiled Wasm artifact
  --input-file <file>            Authorize bounded Core input backing
  --source-file <alias> <file>   Authorize an explicit read-only Core source binding (repeatable)
  --arena-words <budget>         Explicit Core storage budget
  --output-file <new-file>       Authorize Core artifact publication
  -h, --help                    Show this help

WASI targets require a compatible installed Wasmtime runtime.
No filesystem or input/storage access is inferred.
Omit the source to use natk.toml in the current directory.
Guest arguments are not supported by the current Natk ABI.";
const BUILD_HELP: &str = "Compile a standalone Natk source file to Wasm without executing it

Usage: natk build <source.nk> [options]

Options:
  --target <target>              core-memoryless (default), wasi-p1, wasi-p2, wasi-p3
  --profile <profile>            release (default) or debug
  --release, -r / --debug        Select release / debug artifact emission
  -o, --output <new-file.wasm>   Artifact path (default: .wasm or .debug.wasm beside source)
  --module <path> <file.nk>      Explicit source module (repeatable)
  --optimization-report          Print verified optimization evidence and warnings
  -h, --help                    Show this help

Existing output files are not overwritten. No runtime or guest permissions
are required. An explicit source or natk.toml in the current directory is required.";

const CHECK_HELP: &str = "Compile and check a standalone Natk source file in memory
Usage: natk check <source.nk> [options]

Options:
  --target <target>              core-memoryless (default), wasi-p1, wasi-p2, wasi-p3
  --profile <profile>            release (default) or debug
  --release, -r / --debug        Select release / debug artifact emission
  --module <path> <file.nk>      Explicit source module (repeatable)
  --optimization-report          Print verified optimization evidence and warnings
  -h, --help                    Show this help

No output artifact is written and no guest code is executed.";
const VERIFY_HELP: &str = "Validate the compiled final artifact and show optimization evidence
Usage: natk verify <source.nk> [options]

Options:
  --target <target>              core-memoryless (default), wasi-p1, wasi-p2, wasi-p3
  --profile <profile>            release (default) or debug
  --release, -r / --debug        Select release / debug artifact emission
  --module <path> <file.nk>      Explicit source module (repeatable)
  -h, --help                    Show this help

Required proof failures are errors; expectation failures are warnings.
No guest code is executed and no output artifact is written.";

const NEW_HELP: &str = "Create a new Natk project
Usage: natk new <directory> [options]

Options:
  --name <name>         Package name (default: directory basename)
  --target <target>     core-memoryless (default), wasi-p1, wasi-p2, wasi-p3
  --profile <profile>   release (default) or debug
  --release, -r / --debug  Record the profile in natk.toml
  -h, --help           Show this help

Creates natk.toml and src/main.nk. The directory must not exist.";
const INIT_HELP: &str = "Initialize a project in an existing directory
Usage: natk init [directory] [options]

Options:
  --name <name>         Package name (default: directory basename)
  --target <target>     core-memoryless (default), wasi-p1, wasi-p2, wasi-p3
  --profile <profile>   release (default) or debug
  --release, -r / --debug  Record the profile in natk.toml
  -h, --help           Show this help

The default directory is the current directory. Existing files are not overwritten.";

const EXPAND_HELP: &str = "Inspect the actual linked syntax tree or final Wasm text
Usage: natk expand <source.nk> [options]

Options:
  --stage <stage>                ast (default), lowered (typed operations), or wasm (final WAT)
  --wat                          Alias for --stage wasm
  --target <target>              core-memoryless (default), wasi-p1, wasi-p2, wasi-p3
  --profile <profile>            release (default) or debug
  --release, -r / --debug        Select release / debug artifact emission
  --module <path> <file.nk>      Explicit source module (repeatable)
  --optimization-report          Print verified optimization evidence and warnings
  -h, --help                    Show this help

The linked AST is a debug representation with resolved names, not valid
reconstructed Natk source. The compiler's actual final artifact is validated.
No guest code is executed and no output file is written.";

const FMT_HELP: &str = "Format a standalone Natk source file

Usage: natk fmt [source.nk] [--check]

Options:
  --check    Return exit 1 if formatting is required, without writing
  -h, --help Show this help

Omit the source to format src/main.nk in the current natk.toml project.
Only the selected file is formatted. Invalid syntax remains unchanged.
No code is executed.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Run,
    Build,
    Check,
    Verify,
    Expand,
    Fmt,
    New,
    Init,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Build => "build",
            Self::Check => "check",
            Self::Verify => "verify",
            Self::Expand => "expand",
            Self::Fmt => "fmt",
            Self::New => "new",
            Self::Init => "init",
        }
    }
    fn help(self) -> &'static str {
        match self {
            Self::Run => RUN_HELP,
            Self::Build => BUILD_HELP,
            Self::Check => CHECK_HELP,
            Self::Verify => VERIFY_HELP,
            Self::Expand => EXPAND_HELP,
            Self::Fmt => FMT_HELP,
            Self::New => NEW_HELP,
            Self::Init => INIT_HELP,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Target {
    #[default]
    Core,
    P1,
    P2,
    P3,
}

impl Target {
    fn parse(value: &str) -> RunResult<Self> {
        match value {
            "core-memoryless" => Ok(Self::Core),
            "wasi-p1" => Ok(Self::P1),
            "wasi-p2" => Ok(Self::P2),
            "wasi-p3" => Ok(Self::P3),
            _ => Err(usage(format!("unsupported target {value:?}"))),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Core => "core-memoryless",
            Self::P1 => "wasi-p1",
            Self::P2 => "wasi-p2",
            Self::P3 => "wasi-p3",
        }
    }
}
type Failure = (i32, String, bool);
type RunResult<T> = Result<T, Failure>;
fn usage(message: impl Into<String>) -> Failure {
    (2, message.into(), true)
}
fn authorization(message: impl Into<String>) -> Failure {
    (2, message.into(), false)
}
fn failure(message: impl Into<String>) -> Failure {
    (1, message.into(), false)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExpandStage {
    Ast,
    Lowered,
    Wasm,
}
fn parse_build_profile(value: &str) -> RunResult<BuildProfile> {
    match value {
        "release" => Ok(BuildProfile::Release),
        "debug" => Ok(BuildProfile::Debug),
        _ => Err(usage(format!(
            "unsupported build profile {value:?}; expected debug or release"
        ))),
    }
}

struct Options {
    source: PathBuf,
    target: Target,
    profile: BuildProfile,
    dir: Option<PathBuf>,
    permission_strict: bool,
    expand_stage: ExpandStage,
    modules: Vec<(String, PathBuf)>,
    report: bool,
    fuel: Option<u64>,
    emit: Option<PathBuf>,
    input: Option<PathBuf>,
    source_files: Vec<(String, PathBuf)>,
    arena: Option<usize>,
    output: Option<PathBuf>,
}
fn value(args: &mut impl Iterator<Item = OsString>, flag: &str) -> RunResult<OsString> {
    args.next()
        .ok_or_else(|| usage(format!("{flag} requires a value")))
}
fn set_once<T>(slot: &mut Option<T>, val: T, flag: &str) -> RunResult<()> {
    if slot.is_some() {
        return Err(usage(format!("duplicate option {flag}")));
    }
    *slot = Some(val);
    Ok(())
}
fn parse(args: impl Iterator<Item = OsString>, mode: Mode) -> RunResult<Options> {
    let mut args = args.peekable();
    let project = if args
        .peek()
        .is_none_or(|a| a.to_string_lossy().starts_with('-'))
    {
        project::discover()?
    } else {
        None
    };
    let (source, default_target, default_profile, permission_strict) =
        if let Some(project) = project {
            (
                project.source,
                project.target,
                project.profile,
                project.permission_strict,
            )
        } else {
            let source = args.next().ok_or_else(|| {
                usage(format!(
                    "{} requires an explicit source path or natk.toml in the current directory",
                    mode.name()
                ))
            })?;
            if source.to_string_lossy().starts_with('-') {
                return Err(usage(format!(
                    "{} requires an explicit source path or natk.toml in the current directory",
                    mode.name()
                )));
            }
            (
                PathBuf::from(source),
                Target::Core,
                BuildProfile::Release,
                false,
            )
        };
    let mut opts = Options {
        source,
        target: Target::Core,
        profile: default_profile,
        dir: None,
        permission_strict,
        expand_stage: ExpandStage::Ast,
        modules: Vec::new(),
        report: false,
        fuel: None,
        emit: None,
        input: None,
        source_files: Vec::new(),
        arena: None,
        output: None,
    };
    let mut target = None;
    let mut profile = None;
    let mut policy = None;
    let mut expand_stage = None;
    while let Some(flag) = args.next() {
        let f = flag.to_str().ok_or_else(|| usage("option must be UTF-8"))?;
        match f {
            "--stage" if mode == Mode::Expand => {
                let stage = match value(&mut args, f)?.to_str() {
                    Some("ast") => ExpandStage::Ast,
                    Some("lowered") => ExpandStage::Lowered,
                    Some("wasm") => ExpandStage::Wasm,
                    _ => return Err(usage("expand stage must be ast, lowered or wasm")),
                };
                set_once(&mut expand_stage, stage, "--stage")?;
            }
            "--wat" if mode == Mode::Expand => {
                set_once(&mut expand_stage, ExpandStage::Wasm, "--stage")?
            }
            "-o" | "--output" if mode == Mode::Build => {
                set_once(&mut opts.emit, value(&mut args, f)?.into(), "--output")?;
            }
            "--emit-wasm" if mode == Mode::Build => {
                return Err(usage("build uses -o/--output instead of --emit-wasm"));
            }
            "--dir"
            | "--input-file"
            | "--source-file"
            | "--output-file"
            | "--arena-words"
            | "--fuel"
            | "--permission-policy"
                if mode != Mode::Run =>
            {
                return Err(usage(format!(
                    "{f} is a run option; this command does not execute guest code"
                )));
            }
            "--target" => {
                let t = Target::parse(
                    value(&mut args, f)?
                        .to_str()
                        .ok_or_else(|| usage("target must be UTF-8"))?,
                )?;
                set_once(&mut target, t, f)?;
            }
            "--profile" => {
                let selected = parse_build_profile(
                    value(&mut args, f)?
                        .to_str()
                        .ok_or_else(|| usage("profile must be UTF-8"))?,
                )?;
                set_once(&mut profile, selected, "--profile")?;
            }
            "--debug" => set_once(&mut profile, BuildProfile::Debug, "--profile")?,
            "--release" | "-r" => set_once(&mut profile, BuildProfile::Release, "--profile")?,
            "--permission-policy" => {
                let strict = match value(&mut args, f)?.to_str() {
                    Some("warn") => false,
                    Some("strict") => true,
                    _ => return Err(usage("permission-policy must be warn or strict")),
                };
                set_once(&mut policy, strict, f)?;
            }
            "--dir" => set_once(&mut opts.dir, value(&mut args, f)?.into(), f)?,
            "--emit-wasm" if mode != Mode::Run => {
                return Err(usage("this command does not write an output artifact"));
            }
            "--emit-wasm" => set_once(&mut opts.emit, value(&mut args, f)?.into(), f)?,
            "--input-file" => set_once(&mut opts.input, value(&mut args, f)?.into(), f)?,
            "--source-file" => {
                let alias = value(&mut args, f)?
                    .into_string()
                    .map_err(|_| usage("source alias must be UTF-8"))?;
                let path = PathBuf::from(value(&mut args, f)?);
                if alias.is_empty()
                    || alias.len() > 16
                    || alias == "."
                    || alias == ".."
                    || !alias
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
                    || opts.source_files.iter().any(|(name, _)| name == &alias)
                {
                    return Err(usage("invalid or duplicate source alias"));
                }
                if opts.source_files.len() >= MAX_SOURCE_FILES {
                    return Err(usage("too many source bindings"));
                }
                opts.source_files.push((alias, path));
            }
            "--output-file" => set_once(&mut opts.output, value(&mut args, f)?.into(), f)?,
            "--arena-words" => {
                let n = value(&mut args, f)?
                    .to_str()
                    .and_then(|v| v.parse::<usize>().ok())
                    .filter(|v| *v <= MAX_STORAGE_WORDS)
                    .ok_or_else(|| {
                        usage(format!("{f} requires a budget <= {MAX_STORAGE_WORDS}"))
                    })?;
                set_once(&mut opts.arena, n, f)?;
            }
            "--fuel" => {
                let n = value(&mut args, f)?
                    .to_str()
                    .and_then(|v| v.parse::<u64>().ok())
                    .filter(|v| *v > 0)
                    .ok_or_else(|| usage("--fuel requires a positive integer"))?;
                set_once(&mut opts.fuel, n, f)?;
            }
            "--module" => {
                let name = value(&mut args, f)?
                    .into_string()
                    .map_err(|_| usage("module name must be UTF-8"))?;
                let file = PathBuf::from(value(&mut args, f)?);
                if opts.modules.iter().any(|(existing, _)| existing == &name) {
                    return Err(usage(format!("duplicate module {name}")));
                }
                opts.modules.push((name, file));
            }
            "--optimization-report" if !opts.report => opts.report = true,
            "--" => {
                return Err(usage(
                    "Guest arguments are not supported by the current Natk ABI",
                ));
            }
            _ => return Err(usage(format!("unknown or duplicate option {f}"))),
        }
    }
    opts.target = target.unwrap_or(default_target);
    opts.profile = profile.unwrap_or(default_profile);
    opts.permission_strict = policy.unwrap_or(opts.permission_strict);
    opts.expand_stage = expand_stage.unwrap_or(ExpandStage::Ast);
    if mode == Mode::Build {
        let output = opts.emit.get_or_insert_with(|| {
            let extension = if opts.profile == BuildProfile::Debug {
                "debug.wasm"
            } else {
                "wasm"
            };
            opts.source.with_extension(extension)
        });
        if output.extension().and_then(|s| s.to_str()) != Some("wasm") {
            return Err(usage("build output must have a .wasm extension"));
        }
        return Ok(opts);
    }

    if matches!(mode, Mode::Check | Mode::Verify | Mode::Expand) {
        if mode == Mode::Verify {
            opts.report = true;
        }
        return Ok(opts);
    }
    if (opts.target != Target::Core || opts.dir.is_some())
        && (opts.input.is_some()
            || !opts.source_files.is_empty()
            || opts.arena.is_some()
            || opts.output.is_some())
    {
        return Err(usage(
            "explicit input/storage/output backing is only available for the Core target, without --dir",
        ));
    }
    if !opts.source_files.is_empty() && (opts.input.is_some() || opts.arena.is_none()) {
        return Err(usage(
            "--source-file requires explicit --arena-words and cannot combine with --input-file",
        ));
    }
    if opts.output.is_some() && opts.arena.is_none() {
        return Err(usage(
            "--output-file requires an explicit --arena-words budget",
        ));
    }
    if let Some(dir) = &mut opts.dir {
        *dir = dir
            .canonicalize()
            .map_err(|e| authorization(format!("Cannot authorize directory {dir:?}: {e}")))?;
        if !dir.is_dir() {
            return Err(authorization(format!("Not a directory: {dir:?}")));
        }
        if opts.target != Target::Core && dir.to_string_lossy().contains("::") {
            return Err(usage(
                "WASI --dir cannot contain the runtime's :: guest-path separator",
            ));
        }
    }
    Ok(opts)
}
fn compile_error(errors: Vec<natk_core::Diagnostic>) -> Failure {
    failure(
        errors
            .into_iter()
            .map(|e| {
                format!(
                    "{:?}:{}..{}: {}",
                    e.phase, e.span.start, e.span.end, e.message
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}
fn report(reports: &[OptimizationEvidence], verbose: bool) {
    for e in reports {
        if !verbose && e.status == OptimizationStatus::Verified {
            continue;
        }
        let level = if e.status == OptimizationStatus::Verified {
            "verified"
        } else {
            "warning"
        };
        eprintln!(
            "optimization {level}: {} {:?} in {} [{}] (annotation {}..{}, scope {}..{}, Wasm function {:?}, bytes {:?}, module-wide {}){}",
            e.property,
            e.status,
            e.function,
            e.target,
            e.source_span.start,
            e.source_span.end,
            e.scope_span.start,
            e.scope_span.end,
            e.function_index,
            e.byte_ranges,
            e.module_wide_proof,
            e.witness
                .as_ref()
                .map(|w| format!(": {w}"))
                .unwrap_or_default()
        );
    }
}
fn emit(path: &Path, bytes: &[u8]) -> RunResult<()> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut f| f.write_all(bytes))
        .map_err(|e| failure(format!("Cannot create {path:?}: {e}")))
}
fn maybe_emit(opts: &Options, wasm: &[u8]) -> RunResult<()> {
    if let Some(path) = &opts.emit {
        emit(path, wasm)?;
    }
    Ok(())
}
fn run_wasi(wasm: &[u8], opts: &Options) -> RunResult<i32> {
    maybe_emit(opts, wasm)?;
    let temporary = tempfile::Builder::new()
        .prefix("natk-run-")
        .tempdir()
        .map_err(|e| failure(format!("Cannot create temporary execution directory: {e}")))?;
    let path = temporary.path().join("run.wasm");
    emit(&path, wasm)?;
    let mut cmd = Command::new("wasmtime");
    cmd.arg("run");
    if let Some(dir) = &opts.dir {
        cmd.arg("--dir").arg(dir);
    }
    if let Some(fuel) = opts.fuel {
        cmd.arg("-W").arg(format!("fuel={fuel}"));
    }
    let status = cmd.arg(path).status().map_err(|e| {
        failure(format!(
            "Cannot launch wasmtime (install a runtime supporting the selected WASI target): {e}"
        ))
    })?;
    Ok(status.code().unwrap_or(1))
}
fn imports_test_host(wasm: &[u8]) -> RunResult<bool> {
    use wasmparser::{Parser, Payload};
    for payload in Parser::new(0).parse_all(wasm) {
        if let Payload::ImportSection(imports) =
            payload.map_err(|e| failure(format!("Invalid compiler artifact: {e}")))?
        {
            for import in imports.into_imports() {
                let import =
                    import.map_err(|e| failure(format!("Invalid compiler import: {e}")))?;
                if import.module.starts_with("natk.test.") {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}
enum Compiled {
    Core(Artifact),
    Legacy(WasiLegacyArtifact),
    P3(WasiP3Artifact),
}
impl Compiled {
    fn wasm(&self) -> &[u8] {
        match self {
            Self::Core(a) => a.wasm(),
            Self::Legacy(a) => a.wasm(),
            Self::P3(a) => a.wasm(),
        }
    }
    fn is_file_output(&self) -> bool {
        match self {
            Self::Core(a) => a.is_file_output(),
            Self::Legacy(a) => a.is_file_output(),
            Self::P3(a) => a.is_file_output(),
        }
    }
    fn optimization_report(&self) -> &[OptimizationEvidence] {
        match self {
            Self::Core(a) => a.optimization_report(),
            Self::Legacy(a) => a.optimization_report(),
            Self::P3(a) => a.optimization_report(),
        }
    }
}
fn with_sources<T>(
    opts: &Options,
    run: impl FnOnce(&str, &[SourceModule<'_>]) -> RunResult<T>,
) -> RunResult<T> {
    let source = fs::read_to_string(&opts.source)
        .map_err(|e| failure(format!("Cannot read {:?}: {e}", opts.source)))?;
    let modules = opts
        .modules
        .iter()
        .map(|(name, p)| {
            fs::read_to_string(p)
                .map(|s| (name, s))
                .map_err(|e| failure(format!("Cannot read module {p:?}: {e}")))
        })
        .collect::<RunResult<Vec<_>>>()?;
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend(modules.iter().map(|(name, src)| SourceModule {
        path: name,
        source: src,
    }));
    run(&source, &registry)
}
fn compile_artifact(opts: &Options) -> RunResult<Compiled> {
    with_sources(opts, |source, registry| {
        compile_sources(opts, source, registry)
    })
}
fn compile_sources(
    opts: &Options,
    source: &str,
    registry: &[SourceModule<'_>],
) -> RunResult<Compiled> {
    let compiled = match opts.target {
        Target::P1 => compile_wasi_p1_with_modules_and_profile(source, registry, opts.profile)
            .map(Compiled::Legacy),
        Target::P2 => compile_wasi_p2_with_modules_and_profile(source, registry, opts.profile)
            .map(Compiled::Legacy),
        Target::P3 => compile_wasi_p3_with_modules_and_profile(source, registry, opts.profile)
            .map(Compiled::P3),
        Target::Core => {
            compile_with_modules_and_profile(source, registry, opts.profile).map(Compiled::Core)
        }
    }
    .map_err(compile_error)?;
    report(compiled.optimization_report(), opts.report);
    Ok(compiled)
}
fn expand(opts: Options) -> RunResult<i32> {
    with_sources(&opts, |source, registry| {
        if opts.expand_stage == ExpandStage::Lowered {
            let (artifact, semantic) = match opts.target {
                Target::Core => natk_core::compile_with_modules_profile_and_lowering(
                    source,
                    registry,
                    opts.profile,
                )
                .map(|(a, r)| (Compiled::Core(a), r)),
                Target::P1 => natk_core::compile_wasi_p1_with_modules_profile_and_lowering(
                    source,
                    registry,
                    opts.profile,
                )
                .map(|(a, r)| (Compiled::Legacy(a), r)),
                Target::P2 => natk_core::compile_wasi_p2_with_modules_profile_and_lowering(
                    source,
                    registry,
                    opts.profile,
                )
                .map(|(a, r)| (Compiled::Legacy(a), r)),
                Target::P3 => natk_core::compile_wasi_p3_with_modules_profile_and_lowering(
                    source,
                    registry,
                    opts.profile,
                )
                .map(|(a, r)| (Compiled::P3(a), r)),
            }
            .map_err(compile_error)?;
            report(artifact.optimization_report(), opts.report);
            print!("{semantic}");
            return Ok(0);
        }
        let artifact = compile_sources(&opts, source, registry)?;
        if opts.expand_stage == ExpandStage::Wasm {
            let wat = wasmprinter::print_bytes(artifact.wasm())
                .map_err(|e| failure(format!("Cannot print final Wasm: {e}")))?;
            print!("{wat}");
        } else {
            let linked = natk_core::linked_ast_dump(source, registry).map_err(compile_error)?;
            println!("Linked AST (resolved imports and aliases; debug representation):\n{linked}");
        }
        Ok(0)
    })
}
fn build(opts: Options) -> RunResult<i32> {
    let compiled = compile_artifact(&opts)?;
    let path = opts.emit.as_deref().expect("validated build output");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                failure(format!(
                    "Output {path:?} already exists; choose a new output path with -o"
                ))
            } else {
                failure(format!("Cannot create {path:?}: {error}"))
            }
        })?;
    file.write_all(compiled.wasm())
        .map_err(|error| failure(format!("Cannot write {path:?}: {error}")))?;
    Ok(0)
}
fn check(opts: Options) -> RunResult<i32> {
    if opts.target != Target::Core {
        compile_artifact(&opts)?;
        return Ok(0);
    }
    with_sources(&opts, |source, registry| {
        // The normal path remains full compile-and-check, including existing
        // hard optimization requirements. Only the explicit P1 artifact gate
        // authorizes the separate source-only panic check; no ordinary error
        // or unsupported target is silently reclassified.
        match compile_with_modules_and_profile(source, registry, opts.profile) {
            Ok(artifact) => {
                report(artifact.optimization_report(), opts.report);
                Ok(0)
            }
            Err(errors) if natk_core::is_static_panic_artifact_gate(&errors) => {
                let coverage = natk_core::check_editor(source, registry).map_err(compile_error)?;
                if coverage != natk_core::EditorCheckCoverage::PanicTemplateOnly {
                    return Err(failure("static panic source proof not established"));
                }
                println!("Static panic template source-only check passed; runtime reporting and artifact proof not established.");
                Ok(0)
            }
            Err(errors) => Err(compile_error(errors)),
        }
    })
}
fn verify(opts: Options) -> RunResult<i32> {
    let compiled = compile_artifact(&opts)?;
    match (&compiled, opts.target) {
        (Compiled::Core(a), Target::Core) => verify_artifact(a),
        (Compiled::Legacy(a), Target::P1) => verify_wasi_p1(a.wasm()),
        (Compiled::Legacy(a), Target::P2) => verify_wasi_p2(a.wasm()),
        (Compiled::P3(a), Target::P3) => verify_wasi_p3(a.wasm()),
        _ => Err("artifact target mismatch".into()),
    }
    .map_err(|e| failure(format!("Artifact verification failed: {e}")))?;
    if compiled
        .optimization_report()
        .iter()
        .any(|e| e.required && e.status != OptimizationStatus::Verified)
    {
        return Err(failure("required optimization proof was not verified"));
    }
    println!("Artifact verified");
    Ok(0)
}
fn run(mut opts: Options) -> RunResult<i32> {
    let compiled = compile_artifact(&opts)?;
    match (compiled.is_file_output(), opts.dir.is_some()) {
        (true, false) => {
            const MESSAGE: &str =
                "this program uses filesystem I/O; provide --dir <authorized-directory>";
            if opts.permission_strict {
                return Err(authorization(MESSAGE));
            }
            eprintln!("warning: {MESSAGE}");
        }
        (false, true) => {
            const MESSAGE: &str = "this program does not use filesystem I/O; remove --dir";
            if opts.permission_strict {
                return Err(authorization(MESSAGE));
            }
            eprintln!("warning: {MESSAGE}");
            opts.dir = None;
        }
        _ => {}
    }
    let a = match compiled {
        Compiled::Core(a) => a,
        other => return run_wasi(other.wasm(), &opts),
    };
    if a.requires_codrive_test() || imports_test_host(a.wasm())? {
        return Err(authorization(
            "test host imports are not supported by natk run",
        ));
    }
    if a.requires_source_files() && opts.source_files.is_empty() {
        const MESSAGE: &str =
            "this program uses source-file I/O; provide --source-file <alias> <authorized-file>";
        if opts.permission_strict {
            return Err(authorization(MESSAGE));
        }
        eprintln!("warning: {MESSAGE}");
    }
    if !a.requires_source_files() && !opts.source_files.is_empty() {
        return Err(authorization(
            "source-file authorizations must match the artifact",
        ));
    }
    if a.requires_input() != opts.input.is_some()
        || a.requires_storage() != opts.arena.is_some()
        || a.requires_artifact_output() != opts.output.is_some()
    {
        return Err(authorization(
            "explicit input/storage/output authorizations must match the artifact",
        ));
    }
    let authorized_bytes = if let Some(p) = &opts.input {
        let mut bytes = Vec::new();
        fs::File::open(p)
            .and_then(|f| f.take(MAX_INPUT_BYTES as u64 + 1).read_to_end(&mut bytes))
            .map_err(|e| failure(format!("Cannot read authorized input {p:?}: {e}")))?;
        if bytes.len() > MAX_INPUT_BYTES {
            return Err(failure("authorized input exceeds 64 MiB bound"));
        }
        Some(bytes)
    } else {
        None
    };
    // Explicit caller-selected paths are opened read-only *outside* the guest.
    // The guest sees short aliases, never a path or ambient directory.
    let authorized_sources = if a.requires_source_files() {
        let mut files = Vec::new();
        for (name, path) in &opts.source_files {
            if !fs::metadata(path)
                .map_err(|e| failure(format!("Cannot inspect authorized source {path:?}: {e}")))?
                .is_file()
            {
                return Err(authorization(format!(
                    "Authorized source {path:?} is not an ordinary file"
                )));
            }
            let reader = fs::File::open(path)
                .map_err(|e| failure(format!("Cannot open authorized source {path:?}: {e}")))?;
            if !reader
                .metadata()
                .map_err(|e| failure(format!("Cannot inspect opened source {path:?}: {e}")))?
                .is_file()
            {
                return Err(authorization(format!(
                    "Authorized source {path:?} is not an ordinary file"
                )));
            }
            files.push(SourceBinding {
                name: name.clone(),
                reader: Box::new(reader),
            });
        }
        Some(files)
    } else {
        None
    };
    maybe_emit(&opts, a.wasm())?;
    let result = if let Some(path) = &opts.output {
        let execution = if let Some(sources) = authorized_sources {
            execute_with_source_files_and_output(
                &a,
                opts.fuel.unwrap_or(100_000_000),
                sources,
                opts.arena.expect("validated budget"),
            )
            .map(|(value, publication)| (value, publication, None))
        } else {
            execute_with_artifact_and_diagnostics(
                &a,
                opts.fuel.unwrap_or(100_000_000),
                authorized_bytes,
                opts.arena.expect("validated budget"),
            )
        };
        execution.and_then(|(value, publication, diagnostics)| {
            if let Some(diagnostics) = diagnostics {
                for row in diagnostics.rows() {
                    let status = if row.status == 106 {
                        "retained"
                    } else {
                        "unproved"
                    };
                    eprintln!(
                        "warning: optimization expectation {} {status} at source bytes {}..{}",
                        row.property_name(),
                        row.start,
                        row.end
                    );
                }
            }
            let publication = publication.ok_or_else(|| {
                format!("source did not publish an artifact (entry returned {value:?})")
            })?;
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .map_err(|e| format!("Cannot create authorized artifact {path:?}: {e}"))?;
            publication
                .write_to(&mut output)
                .and_then(|_| output.sync_all())
                .map_err(|e| format!("Artifact output failed at {path:?}: {e}"))?;
            Ok(value)
        })
    } else {
        let budget = opts
            .fuel
            .unwrap_or(if authorized_bytes.is_some() || opts.arena.is_some() {
                100_000_000
            } else {
                1_000_000
            });
        if let Some(sources) = authorized_sources {
            execute_with_source_files(&a, budget, sources, opts.arena.expect("validated budget"))
        } else {
            match (authorized_bytes, opts.arena, &opts.dir) {
                (Some(bytes), Some(words), None) => {
                    execute_with_input_and_storage(&a, budget, bytes, words)
                }
                (Some(bytes), None, None) => execute_with_input(&a, budget, bytes),
                (None, Some(words), None) => execute_with_storage(&a, budget, words),
                (None, None, directory) if a.is_file_output() => {
                    execute_with_filesystem_permission(
                        &a,
                        budget,
                        directory.as_deref(),
                        Arc::new(AtomicBool::new(false)),
                    )
                    .map(|(v, _)| v)
                }
                (None, None, None) => execute(&a, budget),
                _ => Err("unsupported combined backing/output target".into()),
            }
        }
    }
    .map_err(|e| failure(format!("Execution failed: {e}")))?;
    match result {
        Value::U64(n) => println!("{n}"),
        Value::Bool(b) => println!("{b}"),
        Value::Str16 { bytes, len } => println!(
            "{}",
            std::str::from_utf8(&bytes[..len as usize]).expect("validated UTF-8")
        ),
        Value::Enum { tag, payload } => {
            if let Some(success) = a.stdout_success_tag() {
                if tag == success && payload == 0 {
                    return Ok(0);
                }
                return Err(failure(format!(
                    "I/O error kind={}, written={}",
                    payload >> 32,
                    payload & 0xffffffff
                )));
            }
            println!("enum({tag}, {payload})");
        }
        Value::EnumWide { tag, payload, len } => {
            println!("enum({tag}, {:?})", &payload[..len as usize])
        }
        Value::Product { fields, len } => println!("{:?}", &fields[..len as usize]),
        Value::Unit => {}
    }
    Ok(0)
}

fn main() {
    let mut args = env::args_os().skip(1);
    let command = args.next();
    let mode = match command.as_deref().and_then(|s| s.to_str()) {
        Some("run") => Some(Mode::Run),
        Some("build") => Some(Mode::Build),
        Some("check") => Some(Mode::Check),
        Some("verify") => Some(Mode::Verify),
        Some("expand") => Some(Mode::Expand),
        Some("fmt") => Some(Mode::Fmt),
        Some("new") => Some(Mode::New),
        Some("init") => Some(Mode::Init),
        _ => None,
    };
    let compiler_command = command.as_deref().and_then(|s| s.to_str()) == Some("compiler");
    let result = if compiler_command {
        compiler_build::run(args)
    } else if let Some(mode) = mode {
        let mut args = args.peekable();
        if args
            .peek()
            .is_some_and(|arg| arg == "--help" || arg == "-h")
        {
            args.next();
            if args.next().is_some() {
                Err(usage("unexpected argument after help option"))
            } else {
                println!("{}", mode.help());
                Ok(0)
            }
        } else if matches!(mode, Mode::New | Mode::Init) {
            project::create(mode, args)
        } else if mode == Mode::Fmt {
            format::run(args)
        } else {
            parse(args, mode).and_then(|opts| match mode {
                Mode::Run => run(opts),
                Mode::Build => build(opts),
                Mode::Check => check(opts),
                Mode::Verify => verify(opts),
                Mode::Expand => expand(opts),
                Mode::New | Mode::Init | Mode::Fmt => unreachable!("handled separately"),
            })
        }
    } else {
        match command.as_deref().and_then(|s| s.to_str()) {
            Some("--help" | "-h") => {
                if args.next().is_some() {
                    Err(usage("unexpected argument after help option"))
                } else {
                    println!("{TOP_HELP}");
                    Ok(0)
                }
            }
            Some("help") => match args.next() {
                None => {
                    println!("{TOP_HELP}");
                    Ok(0)
                }
                Some(arg) if arg == "compiler" => {
                    match args.next().as_deref().and_then(|s| s.to_str()) {
                        None => {
                            println!("{}", compiler_build::HELP);
                            Ok(0)
                        }
                        Some("build") if args.next().is_none() => {
                            println!("{}", compiler_build::HELP);
                            Ok(0)
                        }
                        _ => Err(usage("unknown compiler help topic")),
                    }
                }
                Some(arg) if arg == "run" && args.next().is_none() => {
                    println!("{RUN_HELP}");
                    Ok(0)
                }
                Some(arg) if arg == "build" && args.next().is_none() => {
                    println!("{BUILD_HELP}");
                    Ok(0)
                }
                Some(arg) if arg == "check" && args.next().is_none() => {
                    println!("{CHECK_HELP}");
                    Ok(0)
                }
                Some(arg) if arg == "verify" && args.next().is_none() => {
                    println!("{VERIFY_HELP}");
                    Ok(0)
                }
                Some(arg) if arg == "expand" && args.next().is_none() => {
                    println!("{EXPAND_HELP}");
                    Ok(0)
                }
                Some(arg) if arg == "fmt" && args.next().is_none() => {
                    println!("{FMT_HELP}");
                    Ok(0)
                }
                Some(arg) if arg == "new" && args.next().is_none() => {
                    println!("{NEW_HELP}");
                    Ok(0)
                }
                Some(arg) if arg == "init" && args.next().is_none() => {
                    println!("{INIT_HELP}");
                    Ok(0)
                }
                _ => Err(usage("unknown help topic")),
            },
            Some("--version" | "-V") => {
                if args.next().is_some() {
                    Err(usage("unexpected argument after version option"))
                } else {
                    println!("natk {}", env!("CARGO_PKG_VERSION"));
                    Ok(0)
                }
            }
            _ => Err(usage("expected a supported subcommand")),
        }
    };
    match result {
        Ok(code) => std::process::exit(code),
        Err((code, message, show_usage)) => {
            eprintln!("{message}");
            if show_usage {
                if compiler_command {
                    eprintln!("Usage: natk compiler build [options]");
                    eprintln!("For more information, try 'natk compiler build --help'.");
                } else if let Some(mode) = mode {
                    let argument = match mode {
                        Mode::New => "<directory>",
                        Mode::Init => "[directory]",
                        Mode::Fmt => "[source.nk]",
                        _ => "<source.nk>",
                    };
                    eprintln!("Usage: natk {} {argument} [options]", mode.name());
                    eprintln!("For more information, try 'natk {} --help'.", mode.name());
                } else {
                    eprintln!("Usage: natk <command> [options]");
                    eprintln!("For more information, try 'natk --help'.");
                }
            }
            std::process::exit(code);
        }
    }
}

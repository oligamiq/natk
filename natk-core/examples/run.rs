//! Compile strict memoryless Core Wasm and drive the entry and explicit host interests.
use natk_core::{MAX_INPUT_BYTES, execute_with_input};
use natk_core::{
    OptimizationEvidence, OptimizationStatus, STANDARD_MODULES, SourceModule, Value,
    compile_wasi_p1_with_modules, compile_wasi_p2_with_modules, compile_wasi_p3_with_modules,
    compile_with_modules, execute, execute_with_directory,
};
use std::{env, fs, path::Path, process::ExitCode};

fn emit(path: &Path, wasm: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(wasm)
}
fn report(errors: Vec<natk_core::Diagnostic>) {
    for error in errors {
        eprintln!(
            "{:?}:{}..{}: {}",
            error.phase, error.span.start, error.span.end, error.message
        );
    }
}

fn report_optimization(reports: &[OptimizationEvidence], verbose: bool) {
    for evidence in reports {
        if !verbose && evidence.status == OptimizationStatus::Verified {
            continue;
        }
        let level = if evidence.status == OptimizationStatus::Verified {
            "verified"
        } else {
            "warning"
        };
        eprintln!(
            "optimization {level}: {} {:?} in {} [{}] (annotation {}..{}, scope {}..{}, Wasm function {:?}, bytes {:?}, module-wide {}){}",
            evidence.property,
            evidence.status,
            evidence.function,
            evidence.target,
            evidence.source_span.start,
            evidence.source_span.end,
            evidence.scope_span.start,
            evidence.scope_span.end,
            evidence.function_index,
            evidence.byte_ranges,
            evidence.module_wide_proof,
            evidence
                .witness
                .as_ref()
                .map(|w| format!(": {w}"))
                .unwrap_or_default()
        );
    }
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let Some(source_path) = args.next() else {
        eprintln!(
            "Usage: cargo run -p natk-core --example run -- <source.nk> [--target core-memoryless|wasi-p1|wasi-p2|wasi-p3] [--emit-wasm <file.wasm>] [--file-dir <authorized-directory>] [--optimization-report] [--module <path> <file.nk>]... [--input-file <authorized-file>]"
        );
        return ExitCode::from(2);
    };
    let mut out = None;
    let mut target = None;
    let mut file_dir = None;
    let mut input_file = None;
    let mut optimization_report = false;
    let mut module_files = Vec::new();
    while let Some(flag) = args.next() {
        if flag == "--module" {
            let (Some(name), Some(file)) = (args.next(), args.next()) else {
                eprintln!("--module requires explicit module path and file");
                return ExitCode::from(2);
            };
            let Ok(name) = name.into_string() else {
                eprintln!("module path must be UTF-8");
                return ExitCode::from(2);
            };
            let source = match fs::read_to_string(&file) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Cannot read module {:?}: {e}", file);
                    return ExitCode::FAILURE;
                }
            };
            module_files.push((name, source));
        } else if flag == "--optimization-report" && !optimization_report {
            optimization_report = true;
        } else if flag == "--emit-wasm" && out.is_none() {
            let Some(path) = args.next() else {
                eprintln!("--emit-wasm requires one output path");
                return ExitCode::from(2);
            };
            out = Some(std::path::PathBuf::from(path));
        } else if flag == "--input-file" && input_file.is_none() {
            let Some(path) = args.next() else {
                eprintln!("--input-file requires one explicit file");
                return ExitCode::from(2);
            };
            input_file = Some(std::path::PathBuf::from(path));
        } else if flag == "--file-dir" && file_dir.is_none() {
            let Some(path) = args.next() else {
                eprintln!("--file-dir requires explicit directory");
                return ExitCode::from(2);
            };
            file_dir = Some(std::path::PathBuf::from(path));
        } else if flag == "--target" && target.is_none() {
            let Some(value) = args.next() else {
                eprintln!("--target requires core-memoryless, wasi-p1, wasi-p2 or wasi-p3");
                return ExitCode::from(2);
            };
            if value != "core-memoryless"
                && value != "wasi-p1"
                && value != "wasi-p2"
                && value != "wasi-p3"
            {
                eprintln!("unsupported target");
                return ExitCode::from(2);
            }
            target = Some(value);
        } else {
            eprintln!("unknown or duplicate option");
            return ExitCode::from(2);
        }
    }
    let p3 = target.as_deref().is_some_and(|value| value == "wasi-p3");
    let p1 = target.as_deref().is_some_and(|value| value == "wasi-p1");
    let p2 = target.as_deref().is_some_and(|value| value == "wasi-p2");
    if input_file.is_some() && (p1 || p2 || p3 || file_dir.is_some()) {
        eprintln!("initial input capability is only supported by the explicit Core input runner");
        return ExitCode::from(2);
    }
    if (p1 || p2 || p3) && file_dir.is_some() {
        eprintln!("authorize WASI directory via the runtime --dir option");
        return ExitCode::from(2);
    }
    if (p1 || p2 || p3) && out.is_none() {
        eprintln!(
            "WASI target requires --emit-wasm; run the emitted artifact with wasmtime run <file>"
        );
        return ExitCode::from(2);
    }
    let source = match fs::read_to_string(&source_path) {
        Ok(source) => source,
        Err(e) => {
            eprintln!("Cannot read {:?}: {e}", source_path);
            return ExitCode::FAILURE;
        }
    };
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend(
        module_files
            .iter()
            .map(|(path, source)| SourceModule { path, source }),
    );
    if p1 || p2 {
        let compiled = match if p1 {
            compile_wasi_p1_with_modules(&source, &registry)
        } else {
            compile_wasi_p2_with_modules(&source, &registry)
        } {
            Ok(artifact) => artifact,
            Err(errors) => {
                report(errors);
                return ExitCode::FAILURE;
            }
        };
        report_optimization(compiled.optimization_report(), optimization_report);
        let path = out.expect("validated output path");
        if let Err(e) = emit(&path, compiled.wasm()) {
            eprintln!("Cannot create {:?}: {e}", path);
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }
    if p3 {
        let compiled = match compile_wasi_p3_with_modules(&source, &registry) {
            Ok(artifact) => artifact,
            Err(errors) => {
                report(errors);
                return ExitCode::FAILURE;
            }
        };
        report_optimization(compiled.optimization_report(), optimization_report);
        let path = out.expect("validated output path");
        if let Err(e) = emit(&path, compiled.wasm()) {
            eprintln!("Cannot create {:?}: {e}", path);
            return ExitCode::FAILURE;
        }
        // This target emits a standard Component Model command; the caller
        // executes it with an independently installed WASI P3 runtime.
        return ExitCode::SUCCESS;
    }
    let compiled = match compile_with_modules(&source, &registry) {
        Ok(artifact) => artifact,
        Err(errors) => {
            report(errors);
            return ExitCode::FAILURE;
        }
    };
    report_optimization(compiled.optimization_report(), optimization_report);
    if let Some(path) = out
        && let Err(e) = emit(&path, compiled.wasm())
    {
        eprintln!("Cannot create {:?}: {e}", path);
        return ExitCode::FAILURE;
    }
    let result = if let Some(path) = input_file {
        if !compiled.requires_input() {
            eprintln!("artifact does not request input capability");
            return ExitCode::from(2);
        }
        use std::io::Read as _;
        let mut bytes = Vec::new();
        let input = fs::File::open(&path).and_then(|file| {
            file.take(MAX_INPUT_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
        });
        if let Err(e) = input {
            eprintln!("Cannot read authorized input {:?}: {e}", path);
            return ExitCode::FAILURE;
        }
        if bytes.len() > MAX_INPUT_BYTES {
            eprintln!("authorized input exceeds 64 MiB bound");
            return ExitCode::FAILURE;
        }
        execute_with_input(&compiled, 100_000_000, bytes)
    } else if let Some(dir) = file_dir {
        execute_with_directory(
            &compiled,
            1_000_000,
            &dir,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        )
        .map(|(v, _)| v)
    } else {
        execute(&compiled, 1_000_000)
    };
    match result {
        Ok(Value::U64(n)) => {
            println!("{n}");
            ExitCode::SUCCESS
        }
        Ok(Value::Bool(b)) => {
            println!("{b}");
            ExitCode::SUCCESS
        }
        Ok(Value::Str16 { bytes, len }) => {
            println!(
                "{}",
                std::str::from_utf8(&bytes[..len as usize]).expect("validated UTF-8")
            );
            ExitCode::SUCCESS
        }
        Ok(Value::Enum { tag, payload }) => {
            if let Some(success) = compiled.stdout_success_tag() {
                if tag == success && payload == 0 {
                    return ExitCode::SUCCESS;
                }
                eprintln!(
                    "I/O error kind={}, written={}",
                    payload >> 32,
                    payload & 0xffffffff
                );
                return ExitCode::FAILURE;
            }
            println!("enum({tag}, {payload})");
            ExitCode::SUCCESS
        }
        Ok(Value::EnumWide { tag, payload, len }) => {
            println!("enum({tag}, {:?})", &payload[..len as usize]);
            ExitCode::SUCCESS
        }
        Ok(Value::Product { fields, len }) => {
            println!("{:?}", &fields[..len as usize]);
            ExitCode::SUCCESS
        }
        Ok(Value::Unit) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Execution failed: {e}");
            ExitCode::FAILURE
        }
    }
}

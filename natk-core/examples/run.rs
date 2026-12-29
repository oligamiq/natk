//! Compile strict memoryless Core Wasm and drive the entry and explicit host interests.
use natk_core::{
    MAX_INPUT_BYTES, MAX_STORAGE_WORDS,
    codrive::{ParentEvent, TestWake},
    execute_with_artifact_and_diagnostics, execute_with_codrive_deadline_wakes,
    execute_with_codrive_parent_events, execute_with_codrive_report, execute_with_codrive_wakes,
    execute_with_input, execute_with_input_and_storage, execute_with_storage,
    load_bootstrap_artifact,
};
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
    let Some(first) = args.next() else {
        eprintln!(
            "Usage: cargo run -p natk-core --example run -- <source.nk> [--target core-memoryless|wasi-p1|wasi-p2|wasi-p3] [--emit-wasm <file.wasm>] [--file-dir <authorized-directory>] [--optimization-report] [--module <path> <file.nk>]... [--input-file <authorized-file>] [--arena-words <budget>] [--fuel <limit>] [--codrive-test [--codrive-wake left|right]... | --codrive-parent-test [--codrive-parent-event left|right|stop]... | --codrive-deadline-test [--codrive-deadline-wake left|right]...] [--output-file <authorized-new-artifact>]"
        );
        eprintln!(
            "       cargo run -p natk-core --example run -- --run-wasm <artifact.wasm> [--file-dir <authorized-directory>] [--input-file <authorized-file>] [--arena-words <budget>] [--fuel <limit>] [--codrive-test [--codrive-wake left|right]... | --codrive-parent-test [--codrive-parent-event left|right|stop]... | --codrive-deadline-test [--codrive-deadline-wake left|right]...] [--output-file <authorized-new-artifact>]"
        );
        return ExitCode::from(2);
    };
    let run_wasm = first == "--run-wasm";
    let source_path = if run_wasm {
        let Some(path) = args.next() else {
            eprintln!("--run-wasm requires an explicit artifact file");
            return ExitCode::from(2);
        };
        path
    } else {
        first
    };
    let mut out = None;
    let mut target = None;
    let mut file_dir = None;
    let mut input_file = None;
    let mut arena_words = None;
    let mut output_file = None;
    let mut fuel = None;
    let mut optimization_report = false;
    let mut codrive_test = false;
    let mut codrive_parent_test = false;
    let mut codrive_deadline_test = false;
    let mut codrive_deadline_wakes = Vec::new();
    let mut codrive_parent_events = Vec::new();
    let mut codrive_wakes = Vec::new();
    let mut module_files = Vec::new();
    while let Some(flag) = args.next() {
        if flag == "--module" && !run_wasm {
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
        } else if flag == "--codrive-test" && !codrive_test {
            codrive_test = true;
        } else if flag == "--codrive-parent-test" && !codrive_parent_test {
            codrive_parent_test = true;
        } else if flag == "--codrive-deadline-test" && !codrive_deadline_test {
            codrive_deadline_test = true;
        } else if flag == "--codrive-deadline-wake" {
            match args.next().and_then(|v| v.into_string().ok()).as_deref() {
                Some("left") => codrive_deadline_wakes.push(TestWake::Left),
                Some("right") => codrive_deadline_wakes.push(TestWake::Right),
                _ => {
                    eprintln!("--codrive-deadline-wake requires left or right");
                    return ExitCode::from(2);
                }
            }
        } else if flag == "--codrive-parent-event" {
            match args.next().and_then(|v| v.into_string().ok()).as_deref() {
                Some("left") => codrive_parent_events.push(ParentEvent::Left),
                Some("right") => codrive_parent_events.push(ParentEvent::Right),
                Some("stop") => codrive_parent_events.push(ParentEvent::Stop),
                _ => {
                    eprintln!("--codrive-parent-event requires left, right or stop");
                    return ExitCode::from(2);
                }
            }
        } else if flag == "--codrive-wake" {
            match args.next().and_then(|v| v.into_string().ok()).as_deref() {
                Some("left") => codrive_wakes.push(TestWake::Left),
                Some("right") => codrive_wakes.push(TestWake::Right),
                _ => {
                    eprintln!("--codrive-wake requires left or right");
                    return ExitCode::from(2);
                }
            }
        } else if flag == "--optimization-report" && !run_wasm && !optimization_report {
            optimization_report = true;
        } else if flag == "--emit-wasm" && !run_wasm && out.is_none() {
            let Some(path) = args.next() else {
                eprintln!("--emit-wasm requires one output path");
                return ExitCode::from(2);
            };
            out = Some(std::path::PathBuf::from(path));
        } else if flag == "--output-file" && output_file.is_none() {
            let Some(path) = args.next() else {
                eprintln!("--output-file requires one explicit path");
                return ExitCode::from(2);
            };
            output_file = Some(std::path::PathBuf::from(path));
        } else if flag == "--arena-words" && arena_words.is_none() {
            let Some(n) = args
                .next()
                .and_then(|s| s.into_string().ok())
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|n| *n <= MAX_STORAGE_WORDS)
            else {
                eprintln!("--arena-words requires an explicit budget <= {MAX_STORAGE_WORDS}");
                return ExitCode::from(2);
            };
            arena_words = Some(n);
        } else if flag == "--fuel" && fuel.is_none() {
            let Some(n) = args
                .next()
                .and_then(|s| s.into_string().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|n| *n > 0)
            else {
                eprintln!("--fuel requires a positive integer");
                return ExitCode::from(2);
            };
            fuel = Some(n);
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
        } else if flag == "--target" && !run_wasm && target.is_none() {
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
    if usize::from(codrive_test)
        + usize::from(codrive_parent_test)
        + usize::from(codrive_deadline_test)
        > 1
        || !codrive_wakes.is_empty() && !codrive_test
        || !codrive_parent_events.is_empty() && !codrive_parent_test
        || !codrive_deadline_wakes.is_empty() && !codrive_deadline_test
        || (codrive_test || codrive_parent_test || codrive_deadline_test)
            && (p1
                || p2
                || p3
                || input_file.is_some()
                || arena_words.is_some()
                || output_file.is_some()
                || file_dir.is_some())
    {
        eprintln!(
            "Co-Drive ordinary, protected parent and deadline test capabilities are explicit and mutually exclusive; events require matching test flag; do not combine with other backing"
        );
        return ExitCode::from(2);
    }
    if (input_file.is_some() || arena_words.is_some() || output_file.is_some())
        && (p1 || p2 || p3 || file_dir.is_some())
    {
        eprintln!(
            "initial backing capabilities are only supported by the explicit Core backing runner"
        );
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
    let compiled = if run_wasm {
        use std::io::Read as _;
        let mut bytes = Vec::new();
        let read = fs::File::open(&source_path)
            .and_then(|f| f.take(MAX_INPUT_BYTES as u64 + 1).read_to_end(&mut bytes));
        if let Err(e) = read {
            eprintln!("Cannot read artifact {:?}: {e}", source_path);
            return ExitCode::FAILURE;
        }
        if bytes.len() > MAX_INPUT_BYTES {
            eprintln!("bootstrap artifact exceeds 64 MiB bound");
            return ExitCode::FAILURE;
        }
        match load_bootstrap_artifact(bytes) {
            Ok(artifact) => artifact,
            Err(e) => {
                eprintln!("Cannot load bootstrap artifact: {e}");
                return ExitCode::FAILURE;
            }
        }
    } else {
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
        match compile_with_modules(&source, &registry) {
            Ok(artifact) => artifact,
            Err(errors) => {
                report(errors);
                return ExitCode::FAILURE;
            }
        }
    };
    report_optimization(compiled.optimization_report(), optimization_report);
    if let Some(path) = out
        && let Err(e) = emit(&path, compiled.wasm())
    {
        eprintln!("Cannot create {:?}: {e}", path);
        return ExitCode::FAILURE;
    }
    if compiled.requires_input() != input_file.is_some()
        || compiled.requires_storage() != arena_words.is_some()
        || compiled.requires_artifact_output() != output_file.is_some()
    {
        eprintln!("explicit input/storage authorizations must match the artifact");
        return ExitCode::from(2);
    }
    if compiled.is_file_output() != file_dir.is_some() {
        eprintln!("explicit --file-dir authorization must match the artifact");
        return ExitCode::from(2);
    }
    if compiled.requires_codrive_test()
        != (codrive_test || codrive_parent_test || codrive_deadline_test)
    {
        eprintln!("explicit Co-Drive test authorization must match the artifact");
        return ExitCode::from(2);
    }
    let mut authorized_bytes = None;
    if let Some(path) = input_file {
        use std::io::Read as _;
        let mut bytes = Vec::new();
        let read = fs::File::open(&path)
            .and_then(|f| f.take(MAX_INPUT_BYTES as u64 + 1).read_to_end(&mut bytes));
        if let Err(e) = read {
            eprintln!("Cannot read authorized input {:?}: {e}", path);
            return ExitCode::FAILURE;
        }
        if bytes.len() > MAX_INPUT_BYTES {
            eprintln!("authorized input exceeds 64 MiB bound");
            return ExitCode::FAILURE;
        }
        authorized_bytes = Some(bytes);
    }
    let result = if codrive_deadline_test {
        execute_with_codrive_deadline_wakes(
            &compiled,
            fuel.unwrap_or(1_000_000),
            codrive_deadline_wakes,
        )
        .map(|(v, report)| {
            eprintln!("Co-Drive deadline test report: {report:?}");
            v
        })
    } else if codrive_parent_test {
        execute_with_codrive_parent_events(
            &compiled,
            fuel.unwrap_or(1_000_000),
            codrive_parent_events,
        )
        .map(|(v, report)| {
            eprintln!("Co-Drive protected parent test report: {report:?}");
            v
        })
    } else if codrive_test {
        let budget = fuel.unwrap_or(1_000_000);
        let result = if codrive_wakes.is_empty() {
            execute_with_codrive_report(&compiled, budget)
        } else {
            execute_with_codrive_wakes(&compiled, budget, codrive_wakes)
        };
        result.map(|(v, report)| {
            eprintln!("Co-Drive test report: {report:?}");
            v
        })
    } else if let Some(path) = output_file {
        execute_with_artifact_and_diagnostics(
            &compiled,
            fuel.unwrap_or(100_000_000),
            authorized_bytes,
            arena_words.expect("validated storage authority"),
        )
        .and_then(|(value, publication, diagnostics)| {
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
                .open(&path)
                .map_err(|e| format!("Cannot create authorized artifact {path:?}: {e}"))?;
            publication
                .write_to(&mut output)
                .and_then(|_| output.sync_all())
                .map_err(|e| format!("Artifact output failed at {path:?}: {e}"))?;
            Ok(value)
        })
    } else {
        match (authorized_bytes, arena_words, file_dir) {
            (Some(bytes), Some(words), None) => {
                execute_with_input_and_storage(&compiled, fuel.unwrap_or(100_000_000), bytes, words)
            }
            (Some(bytes), None, None) => {
                execute_with_input(&compiled, fuel.unwrap_or(100_000_000), bytes)
            }
            (None, Some(words), None) => {
                execute_with_storage(&compiled, fuel.unwrap_or(100_000_000), words)
            }
            (None, None, Some(dir)) => execute_with_directory(
                &compiled,
                fuel.unwrap_or(1_000_000),
                &dir,
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            )
            .map(|(v, _)| v),
            (None, None, None) => execute(&compiled, fuel.unwrap_or(1_000_000)),
            _ => Err("unsupported combined backing/output target".into()),
        }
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

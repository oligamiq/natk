//! Compile strict memoryless Core Wasm and drive the entry and explicit host interests.
use natk_core::{Value, compile, execute};
use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let Some(source_path) = args.next() else {
        eprintln!(
            "Usage: cargo run -p natk-core --example run -- <source.nk> [--emit-wasm <file.wasm>]"
        );
        return ExitCode::from(2);
    };
    let out = match args.next() {
        None => None,
        Some(flag) if flag == "--emit-wasm" => match args.next() {
            Some(path) if args.next().is_none() => Some(path),
            _ => {
                eprintln!("--emit-wasm requires one output path");
                return ExitCode::from(2);
            }
        },
        _ => {
            eprintln!("Unknown option (expected --emit-wasm)");
            return ExitCode::from(2);
        }
    };
    let source = match fs::read_to_string(&source_path) {
        Ok(source) => source,
        Err(e) => {
            eprintln!("Cannot read {:?}: {e}", source_path);
            return ExitCode::FAILURE;
        }
    };
    let compiled = match compile(&source) {
        Ok(artifact) => artifact,
        Err(errors) => {
            for error in errors {
                eprintln!(
                    "{:?}:{}..{}: {}",
                    error.phase, error.span.start, error.span.end, error.message
                );
            }
            return ExitCode::FAILURE;
        }
    };
    // Do not overwrite an arbitrary existing path. The explicit flag names a
    // fresh output artifact; source still lives in the original buffer.
    if let Some(path) = out {
        use std::io::Write;
        let created = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| file.write_all(compiled.wasm()));
        if let Err(e) = created {
            eprintln!("Cannot create {:?}: {e}", path);
            return ExitCode::FAILURE;
        }
    }
    match execute(&compiled, 1_000_000) {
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
        Ok(Value::Unit) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Execution failed: {e}");
            ExitCode::FAILURE
        }
    }
}

//! Inspect a source file through the initial natk frontend.
use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let Some(path) = args.next() else {
        eprintln!("Usage: cargo run -p natk-core --example parse -- <source.nk> [--ast]");
        return ExitCode::from(2);
    };
    let print_ast = match args.next() {
        None => false,
        Some(arg) if arg == "--ast" && args.next().is_none() => true,
        _ => {
            eprintln!("Expected optional --ast");
            return ExitCode::from(2);
        }
    };
    let source = match fs::read_to_string(&path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("Cannot read {:?}: {error}", path);
            return ExitCode::FAILURE;
        }
    };
    match natk_core::parse(&source) {
        Ok(module) => {
            println!("Parsed {:?}: {} top-level items", path, module.items.len());
            if print_ast {
                println!("{module:#?}");
            }
            ExitCode::SUCCESS
        }
        Err(errors) => {
            for error in errors {
                eprintln!(
                    "{:?}:{}..{}: {}",
                    error.phase, error.span.start, error.span.end, error.message
                );
            }
            ExitCode::FAILURE
        }
    }
}

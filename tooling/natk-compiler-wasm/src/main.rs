//! Standard command adapter. stdin: bounded NKB. stdout: binary Wasm on
//! successful compilation. stderr: typed metadata JSON terminated by newline.
//! The command does not open source paths or run the generated program.
use natk_compiler_wasm::{ABI_VERSION, MAX_INPUT_BYTES, Status, Target, compile_bundle};
use std::io::{self, Read, Write};

const USAGE: &str = "Usage: natk-compiler-wasm [--target core-memoryless|wasi-p1|wasi-p2|wasi-p3] [--no-stdlib]\nRead NKB from stdin; write Wasm stdout and JSON metadata stderr.\n";

fn usage_error(message: &str) -> ! {
    let metadata = serde_json::json!({
        "abi_version": ABI_VERSION, "status": "invalid-request",
        "target": null, "artifact_kind": null, "artifact_bytes": 0,
        "entry_type": null, "file_output": false, "core_requirements": null,
        "diagnostics": [{"phase": "transport", "span": null, "message": message}],
        "optimization": []
    });
    eprintln!("{metadata}");
    std::process::exit(2)
}

fn main() {
    let mut target = None;
    let mut stdlib = true;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return;
            }
            "-V" | "--version" => {
                println!("natk-compiler-wasm {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--target" if target.is_none() => {
                let Some(name) = args.next() else {
                    usage_error("missing output target")
                };
                target = Target::from_name(&name);
                if target.is_none() {
                    usage_error("unknown output target");
                }
            }
            "--no-stdlib" if stdlib => {
                stdlib = false;
            }
            _ => usage_error("unknown or repeated command option"),
        }
    }
    let target = target.unwrap_or(Target::CoreMemoryless);
    let mut input = Vec::new();
    if let Err(error) = io::stdin()
        .take((MAX_INPUT_BYTES + 1) as u64)
        .read_to_end(&mut input)
    {
        usage_error(&format!("cannot read request: {error}"));
    }
    let response = compile_bundle(&input, target, stdlib);
    let mut stderr = io::stderr().lock();
    if stderr
        .write_all(response.metadata_bytes())
        .and_then(|_| stderr.write_all(b"\n"))
        .is_err()
    {
        std::process::exit(3);
    }
    drop(stderr);
    if response.metadata().status != Status::Ok {
        std::process::exit(1);
    }
    let Some(artifact) = response.artifact() else {
        std::process::exit(3);
    };
    if io::stdout().write_all(artifact).is_err() {
        std::process::exit(3);
    }
}

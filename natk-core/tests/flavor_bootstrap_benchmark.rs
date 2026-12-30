use natk_core::{STANDARD_MODULES, SourceModule, compile_with_modules};
use std::{fs, path::PathBuf};
use wasmparser::{Operator, Parser, Payload, Validator};

fn count_calls(bytes: &[u8]) -> usize {
    let mut calls = 0;
    for item in Parser::new(0).parse_all(bytes) {
        if let Payload::CodeSectionEntry(body) = item.unwrap() {
            let mut reader = body.get_operators_reader().unwrap();
            while !reader.eof() {
                if matches!(reader.read().unwrap(), Operator::Call { .. }) {
                    calls += 1;
                }
            }
        }
    }
    calls
}

#[test]
#[ignore = "actual native compiler generation; set NATK_FLAVOR_BENCH_DIR to a new directory"]
fn build_actual_natkwritten_compilers_for_flavor_benchmark() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let dest =
        PathBuf::from(std::env::var_os("NATK_FLAVOR_BENCH_DIR").expect("new output directory"));
    fs::create_dir(&dest).unwrap();
    let entry =
        fs::read_to_string(root.join("examples/codes/bootstrap-compile-bundle.nk")).unwrap();

    let mut bootstrap = fs::read_dir(root.join("bootstrap"))
        .unwrap()
        .map(|p| p.unwrap().path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "nk"))
        .map(|p| {
            (
                format!("bootstrap::{}", p.file_stem().unwrap().to_string_lossy()),
                fs::read_to_string(p).unwrap(),
            )
        })
        .collect::<Vec<_>>();
    bootstrap.sort_by(|a, b| a.0.cmp(&b.0));
    let base = STANDARD_MODULES
        .iter()
        .copied()
        .chain(
            bootstrap
                .iter()
                .map(|(path, source)| SourceModule { path, source }),
        )
        .collect::<Vec<_>>();
    // Explicit source copies, not production standard modules: the native
    // compiler need not parse its own annotated library until parity.
    let input=fs::read_to_string(root.join("library/std/io/input.nk")).unwrap()
        .replace("#[host(input_len)]","#[host(input_len)] #[flavor(stable_read,input,trusted_abi)]")
        .replace("pub fn length(","#[flavor(stable_read,input,verified)] #[flavor_cost(core_memoryless,8,1)] pub fn length(")
        .replace("#[host(input_byte)]","#[host(input_byte)] #[flavor(stable_read_keyed,input,at,trusted_abi)]")
        .replace("pub fn byte(","#[flavor(stable_read_keyed,input,at,verified)] #[flavor_cost(core_memoryless,12,1)] pub fn byte(");
    let words = fs::read_to_string(root.join("library/alloc/words.nk"))
        .unwrap()
        .replace(
            "#[host(block_len)]",
            "#[host(block_len)] #[flavor(stable_read,b,trusted_abi)]",
        )
        .replace(
            "pub fn length(",
            "#[flavor(stable_read,b,verified)] #[flavor_cost(core_memoryless,8,1)] pub fn length(",
        ).replace("#[host(block_get)]","#[host(block_get)] #[flavor(stable_read_keyed,b,index,trusted_abi)]")
        .replace("pub fn get(","#[flavor(stable_read_keyed,b,index,verified)] #[flavor_cost(core_memoryless,12,1)] pub fn get(");
    let annotated = base
        .iter()
        .map(|m| SourceModule {
            path: m.path,
            source: match m.path {
                "std::io::input" => &input,
                "alloc::words" => &words,
                _ => m.source,
            },
        })
        .collect::<Vec<_>>();
    for (name, registry) in [("baseline", &base), ("flavor", &annotated)] {
        let start = std::time::Instant::now();
        let artifact = compile_with_modules(&entry, registry).unwrap();
        Validator::new().validate_all(artifact.wasm()).unwrap();
        fs::write(dest.join(format!("{name}.wasm")), artifact.wasm()).unwrap();
        println!(
            "{name}: bytes={} static call instructions={} Rust stage0 build time={:?}",
            artifact.wasm().len(),
            count_calls(artifact.wasm()),
            start.elapsed()
        );
    }
}

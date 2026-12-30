// Actual Natk-written compiler; no Stage0 fallback for the tested program.
use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_artifact_output, load_bootstrap_artifact,
};
use std::{fs, path::Path, sync::OnceLock};
fn compiler() -> &'static Artifact {
    static ART: OnceLock<Artifact> = OnceLock::new();
    ART.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut files: Vec<_> = fs::read_dir(root.join("bootstrap"))
            .unwrap()
            .filter_map(|p| {
                let p = p.unwrap().path();
                (p.extension().and_then(|x| x.to_str()) == Some("nk")).then(|| {
                    (
                        format!("bootstrap::{}", p.file_stem().unwrap().to_str().unwrap()),
                        fs::read_to_string(&p).unwrap(),
                    )
                })
            })
            .collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let mut registry = STANDARD_MODULES.to_vec();
        registry.extend(
            files
                .iter()
                .map(|(path, source)| SourceModule { path, source }),
        );
        let driver =
            fs::read_to_string(root.join("examples/codes/bootstrap-compile-bundle.nk")).unwrap();
        compile_with_modules(&driver, &registry).unwrap()
    })
}
pub fn run(source: &str, paths: &[&str]) -> (Value, Option<Vec<u8>>) {
    let mut entries: Vec<_> = STANDARD_MODULES
        .iter()
        .copied()
        .filter(|m| paths.contains(&m.path))
        .collect();
    entries.sort_by_key(|m| m.path);
    assert_eq!(entries.len(), paths.len());
    run_with_modules(source, &entries)
}

pub fn run_with_modules(source: &str, entries: &[SourceModule<'_>]) -> (Value, Option<Vec<u8>>) {
    run_with_modules_profile(source, entries, "")
}
pub fn run_with_modules_profile(
    source: &str,
    entries: &[SourceModule<'_>],
    root_marker: &str,
) -> (Value, Option<Vec<u8>>) {
    let mut request = format!("{root_marker}\n{}\n{}\n@\n", source.len(), source);
    for m in entries {
        request.push_str(&format!(
            "{}\n{}\n{}\n@\n",
            m.path,
            m.source.len(),
            m.source
        ));
    }
    let budget = request.len() * 32 + 32768;
    let (status, publication) = execute_with_artifact_output(
        compiler(),
        2_000_000_000,
        Some(request.into_bytes()),
        budget,
    )
    .unwrap();
    (status, publication.map(|x| x.into_bytes()))
}
pub fn compile(source: &str, paths: &[&str]) -> Artifact {
    let (status, bytes) = run(source, paths);
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.expect("actual native graph publication");
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    load_bootstrap_artifact(bytes).unwrap()
}

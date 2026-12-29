// Actual native NKB framer plus Rust bootstrap differential.
use natk_core::{
    Artifact, STANDARD_MODULES, SourceBinding, SourceModule, Value, compile_with_modules,
    execute_with_source_files_and_output, load_bootstrap_artifact,
};
use std::{
    fs::{self, File},
    io::{self, Cursor, Read},
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};
const SOURCE: &str = include_str!("../../tooling/native-nkb-framer/main.nk");
const MANIFEST_CAP: usize = 16385;
fn binding(name: &str, bytes: Vec<u8>) -> SourceBinding {
    SourceBinding {
        name: name.into(),
        reader: Box::new(Cursor::new(bytes)),
    }
}
fn actual_file(name: &str, path: PathBuf) -> SourceBinding {
    SourceBinding {
        name: name.into(),
        reader: Box::new(File::open(path).unwrap()),
    }
}
fn rust_artifact() -> Artifact {
    let mut modules = STANDARD_MODULES.to_vec();
    modules.push(SourceModule {
        path: "bootstrap::unicode",
        source: include_str!("../../bootstrap/unicode.nk"),
    });
    compile_with_modules(SOURCE, &modules).unwrap()
}
fn native_artifact() -> Artifact {
    let path = std::env::var_os("NATK_NATIVE_NKB_FRAMER").expect("explicit native framer");
    let bytes = fs::read(path).unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    let artifact = load_bootstrap_artifact(bytes).unwrap();
    assert!(artifact.requires_source_files());
    artifact
}
fn manifest(units: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, (path, bytes)) in units.iter().enumerate() {
        out.extend_from_slice(format!("source{i:02}\t{}\t{path}\n", bytes.len()).as_bytes());
    }
    out
}
fn expected(units: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (path, data) in units {
        out.extend_from_slice(format!("{path}\n{}\n", data.len()).as_bytes());
        out.extend_from_slice(data);
        out.extend_from_slice(b"\n@\n");
    }
    out
}
fn call(a: &Artifact, selected: Vec<SourceBinding>, budget: usize) -> (Value, Option<Vec<u8>>) {
    let (v, publication) =
        execute_with_source_files_and_output(a, 100_000_000, selected, budget).unwrap();
    (v, publication.map(|p| p.into_bytes()))
}
fn bindings(m: Vec<u8>, units: &[(&str, &[u8])]) -> Vec<SourceBinding> {
    let mut out = vec![binding("manifest", m)];
    for (i, (_, b)) in units.iter().enumerate() {
        out.push(binding(&format!("source{i:02}"), b.to_vec()));
    }
    out
}
fn budget(units: &[(&str, &[u8])]) -> usize {
    MANIFEST_CAP + expected(units).len() + units.iter().map(|u| u.1.len()).max().unwrap_or(0) + 1
}
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "natk-native-nkb-framer-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
struct Fail;
impl Read for Fail {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("selected reader failure"))
    }
}
fn exercise(a: &Artifact) {
    let units = [
        (
            "",
            "use alpha::value;use β::other;fn main()->u64{return value()+other();}\n".as_bytes(),
        ),
        (
            "alpha",
            "pub fn value()->u64{return 40;}\r\n// 日本語\n".as_bytes(),
        ),
        ("β", b"pub fn other()->u64{return 2;}\n".as_slice()),
    ];
    let tmp = Temp::new();
    fs::write(tmp.0.join("manifest"), manifest(&units)).unwrap();
    let mut files = vec![actual_file("manifest", tmp.0.join("manifest"))];
    for (i, (_, data)) in units.iter().enumerate() {
        let n = format!("source{i:02}");
        fs::write(tmp.0.join(&n), data).unwrap();
        files.push(actual_file(&n, tmp.0.join(&n)));
    }
    let (v, out) = call(a, files, budget(&units));
    assert_eq!(v, Value::U64(0));
    assert_eq!(out.unwrap(), expected(&units));
    for (i, (_, data)) in units.iter().enumerate() {
        assert_eq!(
            fs::read(tmp.0.join(format!("source{i:02}"))).unwrap(),
            *data
        );
    }
    let (v, out) = call(a, bindings(manifest(&units), &units), budget(&units) - 1);
    assert_eq!((v, out), (Value::U64(7), None));

    let root = &[("", b"fn main()->u64{return 42;}\n".as_slice())];
    for good in [
        "",
        "@core-release",
        "@core-debug",
        "@wasi-p1",
        "@wasi-p1-debug",
        "@wasi-p2",
        "@wasi-p2-debug",
        "@wasi-p3",
        "@wasi-p3-debug",
    ] {
        let u = [(good, root[0].1)];
        assert_eq!(
            call(a, bindings(manifest(&u), &u), budget(&u)),
            (Value::U64(0), Some(expected(&u)))
        );
    }
    let empty = [("", b"".as_slice())];
    assert_eq!(
        call(a, bindings(manifest(&empty), &empty), budget(&empty)),
        (Value::U64(0), Some(expected(&empty)))
    );
    let raw_len = root[0].1.len();
    let bad = [
        format!("source01\t{raw_len}\t\n"),
        format!("source00\t0{raw_len}\t\n"),
        format!("source00\t{raw_len}\t@unknown\n"),
        format!("source00\t{raw_len}\t"),
        format!("source00\t{raw_len}\t\nsource01\t0\tz\nsource02\t0\ta\n"),
        format!("source00\t{raw_len}\t\nsource01\t0\ta\nsource02\t0\ta\n"),
        format!("source00\t{raw_len}\t\nsource01\t0\tfn::module\n"),
        format!("source00\t{raw_len}\t\nsource01\t0\ta::\n"),
        format!("source00\t{raw_len}\t\nsource01\t0\ta / b\n"),
        format!("source00\t{raw_len}\t\nsource01\t0\t{}\n", "a".repeat(241)),
        "source00\t67108865\t\n".into(),
    ];
    for m in bad {
        assert_eq!(
            call(a, bindings(m.into_bytes(), root), 20000),
            (Value::U64(5), None)
        );
    }
    let mut invalid = manifest(root);
    invalid[0] = 0xc0;
    assert_eq!(
        call(a, bindings(invalid, root), 20000),
        (Value::U64(6), None)
    );
    assert_eq!(
        call(a, bindings(vec![b'x'; 16385], root), 20000),
        (Value::U64(3), None)
    );
    assert_eq!(
        call(
            a,
            bindings(format!("source00\t{}\t\n", raw_len - 1).into_bytes(), root),
            20000
        ),
        (Value::U64(3), None)
    );
    assert_eq!(
        call(
            a,
            bindings(format!("source00\t{}\t\n", raw_len + 1).into_bytes(), root),
            20000
        ),
        (Value::U64(4), None)
    );
    for bad_utf8 in [
        vec![0xc0, 0x80],
        vec![0xed, 0xa0, 0x80],
        vec![0xf4, 0x90, 0x80, 0x80],
        vec![0xe3, 0x81],
        vec![0x80],
    ] {
        let u = [("", bad_utf8.as_slice())];
        assert_eq!(
            call(a, bindings(manifest(&u), &u), 20000),
            (Value::U64(6), None)
        );
    }
    assert_eq!(
        call(a, vec![binding("manifest", manifest(root))], 20000),
        (Value::U64(1), None)
    );
    assert_eq!(
        call(
            a,
            vec![
                binding("manifest", manifest(root)),
                SourceBinding {
                    name: "source00".into(),
                    reader: Box::new(Fail)
                }
            ],
            20000
        ),
        (Value::U64(2), None)
    );
    assert_eq!(
        call(a, bindings(manifest(root), root), MANIFEST_CAP - 1),
        (Value::U64(7), None)
    );

    // All 63 permitted source selections (plus manifest = 64 total).
    let paths: Vec<_> = (0..62).map(|i| format!("m{i:02}")).collect();
    let mut many = vec![("", b"".as_slice())];
    many.extend(paths.iter().map(|s| (s.as_str(), b"".as_slice())));
    assert_eq!(
        call(a, bindings(manifest(&many), &many), budget(&many)),
        (Value::U64(0), Some(expected(&many)))
    );
    let mut over = manifest(&many);
    over.extend_from_slice(b"source63\t0\tz\n");
    assert_eq!(call(a, bindings(over, &many), 20000), (Value::U64(5), None));
}

#[test]
fn rust_nkb_framer_manifest_and_bounds() {
    exercise(&rust_artifact());
}
#[test]
#[ignore = "requires exact NATK_NATIVE_NKB_FRAMER native generated raw artifact"]
fn actual_native_nkb_framer_manifest_and_bounds() {
    exercise(&native_artifact());
}

#[test]
#[ignore = "requires exact native framer and stock native compiler command"]
fn actual_native_framer_frames_own_sources_and_compiles_exactly() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let artifact = native_artifact();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let files = [
        ("", "tooling/native-nkb-framer/main.nk"),
        ("alloc::publish", "library/alloc/publish.nk"),
        ("alloc::words", "library/alloc/words.nk"),
        ("bootstrap::unicode", "bootstrap/unicode.nk"),
        ("std::fs::source", "library/std/fs/source.nk"),
    ];
    let bytes: Vec<_> = files
        .iter()
        .map(|(_, p)| fs::read(root.join(p)).unwrap())
        .collect();
    let units: Vec<_> = files
        .iter()
        .zip(&bytes)
        .map(|((n, _), b)| (*n, b.as_slice()))
        .collect();
    let dir = Temp::new();
    fs::write(dir.0.join("manifest"), manifest(&units)).unwrap();
    let mut selected = vec![actual_file("manifest", dir.0.join("manifest"))];
    for (i, (_, p)) in files.iter().enumerate() {
        selected.push(actual_file(&format!("source{i:02}"), root.join(p)));
    }
    let (v, out) = call(&artifact, selected, budget(&units));
    assert_eq!(v, Value::U64(0));
    let framed = out.unwrap();
    assert_eq!(framed, expected(&units));
    let command = std::env::var_os("NATK_NATIVE_SOURCE_READ_COMMAND")
        .expect("explicit native compiler command");
    let mut process = Command::new("wasmtime")
        .args(["run"])
        .arg(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    process.stdin.take().unwrap().write_all(&framed).unwrap();
    let compiled = process.wait_with_output().unwrap();
    assert!(compiled.status.success(), "{:?}", compiled.stderr);
    assert_eq!(compiled.stdout, artifact.wasm());
    if let Some(dir) = std::env::var_os("NATK_NATIVE_NKB_EVIDENCE") {
        let path = PathBuf::from(dir);
        for (name, bytes) in [
            ("self-framed.nkb", framed),
            ("self-framed.raw.wasm", compiled.stdout),
        ] {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path.join(name))
                .unwrap()
                .write_all(&bytes)
                .unwrap();
        }
    }
}

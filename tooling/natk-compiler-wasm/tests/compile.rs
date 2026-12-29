use natk_compiler_wasm::{
    MAX_INPUT_BYTES, MAX_MODULES, Status, Target, compile_bundle, decode_bundle,
};
use wasmi::{Engine, Linker, Module, Store};

fn bundle(root: &str, modules: &[(&str, &str)]) -> Vec<u8> {
    let mut out = format!("\n{}\n{root}\n@\n", root.len()).into_bytes();
    for (path, source) in modules {
        out.extend_from_slice(format!("{path}\n{}\n{source}\n@\n", source.len()).as_bytes());
    }
    out
}

fn run_core(bytes: &[u8]) -> i64 {
    let engine = Engine::default();
    let module = Module::new(&engine, bytes).unwrap();
    let mut store = Store::new(&engine, ());
    let linker = Linker::new(&engine);
    let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
    instance
        .get_typed_func::<(), i64>(&store, "_start")
        .unwrap()
        .call(&mut store, ())
        .unwrap()
}

#[test]
fn framing_borrows_exact_utf8_root_and_modules() {
    let input = bundle(
        "fn main()->u64{42} // 日本語",
        &[("math::helper", "pub fn f()->u64{1}")],
    );
    let decoded = decode_bundle(&input).unwrap();
    assert_eq!(decoded.root, "fn main()->u64{42} // 日本語");
    assert_eq!(decoded.modules[0].path, "math::helper");
    assert_eq!(decoded.modules[0].source, "pub fn f()->u64{1}");
    assert!(decoded.root.as_ptr() >= input.as_ptr());
}

#[test]
fn rejects_invalid_framing_and_explicit_module_registry() {
    for bad in [
        b"".to_vec(),
        b"path\n1\nx\n@\n".to_vec(),
        b"\n429496729600000000000\nx\n@\n".to_vec(),
        b"\n1\n\xff\n@\n".to_vec(),
        b"\n1\nx\n!\n".to_vec(),
        b"\n2\nx\n".to_vec(),
        bundle("x", &[("a", "x"), ("a", "y")]),
        bundle("x", &[("../bad", "x")]),
        bundle("x", &[("a::", "x")]),
        bundle("x", &[("a/b", "x")]),
        bundle("x", &[("9a", "x")]),
        bundle("x", &[("", "x")]),
        vec![b'x'; MAX_INPUT_BYTES + 1],
    ] {
        assert!(decode_bundle(&bad).is_err(), "accepted invalid framing");
    }
    let names: Vec<_> = (0..=MAX_MODULES).map(|n| format!("m{n}")).collect();
    let mods: Vec<_> = names.iter().map(|s| (s.as_str(), "")).collect();
    assert!(decode_bundle(&bundle("x", &mods)).is_err());
}

#[test]
fn explicit_module_compiles_to_actual_executable() {
    let input = bundle(
        "use arithmetic::square; fn main()->u64 {let mut n:u64=4;while n<8{n=n+1;}return square(n)+2;}",
        &[("arithmetic", "pub fn square(n:u64)->u64{return n*n;}")],
    );
    let response = compile_bundle(&input, Target::CoreMemoryless, false);
    assert_eq!(response.metadata().status, Status::Ok);
    let bytes = response.artifact().unwrap();
    assert_eq!(run_core(bytes), 66);
    assert_eq!(response.metadata().artifact_bytes, bytes.len());
}

#[test]
fn actual_diagnostics_and_optional_optimization_evidence() {
    let failed = compile_bundle(
        &bundle("fn main()->u64{return false;}", &[]),
        Target::CoreMemoryless,
        false,
    );
    assert_eq!(failed.metadata().status, Status::CompilerRejected);
    assert!(failed.artifact().is_none());
    assert!(!failed.metadata().diagnostics.is_empty());
    let warned = compile_bundle(
        &bundle(
            "#[expect(computation)]fn main()->u64{let mut x:u64=6;x*7}",
            &[],
        ),
        Target::CoreMemoryless,
        false,
    );
    assert_eq!(warned.metadata().status, Status::Ok);
    assert_eq!(run_core(warned.artifact().unwrap()), 42);
    assert!(
        warned
            .metadata()
            .optimization
            .iter()
            .any(|item| item.property == "computation" && item.status == "retained")
    );
}

#[test]
fn modules_do_not_shadow_stdlib_even_without_imports() {
    let response = compile_bundle(
        &bundle(
            "fn main()->u64{42}",
            &[("core::result", "fn evil()->u64{0}")],
        ),
        Target::CoreMemoryless,
        true,
    );
    assert_eq!(response.metadata().status, Status::InvalidRequest);
    assert!(response.artifact().is_none());
    let response = compile_bundle(
        &bundle(
            "fn main()->u64{42}",
            &[("core::result", "fn custom()->u64{0}")],
        ),
        Target::CoreMemoryless,
        false,
    );
    assert_eq!(response.metadata().status, Status::Ok);
}

#[test]
fn all_existing_wasi_backends_use_actual_verified_compiler() {
    let source = include_str!("../../../examples/codes/hello-world.nk");
    let input = bundle(source, &[]);
    for target in [Target::WasiP1, Target::WasiP2, Target::WasiP3] {
        let absent = compile_bundle(&input, target, false);
        assert_eq!(absent.metadata().status, Status::CompilerRejected);
        assert!(absent.artifact().is_none());
        let built = compile_bundle(&input, target, true);
        assert_eq!(
            built.metadata().status,
            Status::Ok,
            "{:?}",
            built.metadata().diagnostics
        );
        let bytes = built.artifact().unwrap();
        match target {
            Target::WasiP1 => natk_core::verify_wasi_p1(bytes).unwrap(),
            Target::WasiP2 => natk_core::verify_wasi_p2(bytes).unwrap(),
            Target::WasiP3 => natk_core::verify_wasi_p3(bytes).unwrap(),
            _ => unreachable!(),
        }
        assert_eq!(built.metadata().artifact_bytes, bytes.len());
    }
}

#[test]
fn malformed_request_never_has_an_artifact() {
    let response = compile_bundle(b"bad", Target::CoreMemoryless, false);
    assert_eq!(response.metadata().status, Status::InvalidRequest);
    assert!(response.artifact().is_none());
    assert_eq!(response.metadata().artifact_bytes, 0);
}

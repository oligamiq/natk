use natk_core::{
    BuildProfile::{Debug, Release},
    OptimizationStatus, STANDARD_MODULES, SourceModule, compile_wasi_p1,
    compile_wasi_p1_with_modules, compile_wasi_p1_with_modules_and_profile,
    compile_wasi_p1_with_modules_profile_and_lowering, compile_wasi_p1_with_profile,
    compile_wasi_p2, compile_wasi_p2_with_modules, compile_wasi_p2_with_modules_and_profile,
    compile_wasi_p2_with_modules_profile_and_lowering, compile_wasi_p2_with_profile,
    compile_wasi_p3, compile_wasi_p3_with_modules, compile_wasi_p3_with_modules_and_profile,
    compile_wasi_p3_with_modules_profile_and_lowering, compile_wasi_p3_with_profile,
    verify_wasi_p1, verify_wasi_p2, verify_wasi_p3,
};
use wasmparser::{Operator, Parser, Payload};
const HELLO: &str = include_str!("../../examples/codes/hello-world.nk");
const FILE: &str = include_str!("../../examples/codes/hello-file.nk");

fn body_signals(bytes: &[u8]) -> Vec<(usize, usize, usize)> {
    wasmparser::Validator::new().validate_all(bytes).unwrap();
    Parser::new(0)
        .parse_all(bytes)
        .filter_map(|p| {
            let Payload::CodeSectionEntry(b) = p.unwrap() else {
                return None;
            };
            let locals = b
                .get_locals_reader()
                .unwrap()
                .into_iter()
                .map(|l| l.unwrap().0 as usize)
                .sum();
            let mut add = 0;
            let mut branch = 0;
            for op in b.get_operators_reader().unwrap() {
                match op.unwrap() {
                    Operator::I64Add => add += 1,
                    Operator::If { .. } => branch += 1,
                    _ => {}
                }
            }
            Some((add, branch, locals))
        })
        .collect()
}

fn assert_policy_only_changed(r: &[u8], d: &[u8]) {
    assert!(d.len() > r.len());
    let r = body_signals(r);
    let d = body_signals(d);
    assert_eq!(r.len(), d.len());
    let changed = r.iter().zip(&d).filter(|(a, b)| a != b).collect::<Vec<_>>();
    assert_eq!(changed.len(), 1);
    assert!(
        changed[0].1.0 > changed[0].0.0
            && changed[0].1.1 > changed[0].0.1
            && changed[0].1.2 >= changed[0].0.2,
        "actual changed policy signature counts {changed:?}"
    );
}

#[test]
fn wasi_profile_apis_source_policy_and_default_release_are_exact() {
    let policy = STANDARD_MODULES
        .iter()
        .find(|m| m.path == "std::io::buffer")
        .unwrap()
        .source
        .replace(
            "return total - offset;",
            "let b:bool=false&&true;let unused:u64=1+1;return total - offset;",
        );
    let modules = STANDARD_MODULES
        .iter()
        .map(|m| SourceModule {
            path: m.path,
            source: if m.path == "std::io::buffer" {
                &policy
            } else {
                m.source
            },
        })
        .collect::<Vec<_>>();
    for src in [HELLO, FILE] {
        for t in 1..=3 {
            let (
                default,
                explicit,
                debug,
                debug_lowered,
                report,
                plain,
                plain_release,
                plain_debug,
            ) = match t {
                1 => {
                    let (a, report) =
                        compile_wasi_p1_with_modules_profile_and_lowering(src, &modules, Debug)
                            .unwrap();
                    (
                        compile_wasi_p1_with_modules(src, &modules)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                        compile_wasi_p1_with_modules_and_profile(src, &modules, Release)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                        compile_wasi_p1_with_modules_and_profile(src, &modules, Debug)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                        a.wasm().to_vec(),
                        report,
                        compile_wasi_p1(src).unwrap().wasm().to_vec(),
                        compile_wasi_p1_with_profile(src, Release)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                        compile_wasi_p1_with_profile(src, Debug)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                    )
                }
                2 => {
                    let (a, report) =
                        compile_wasi_p2_with_modules_profile_and_lowering(src, &modules, Debug)
                            .unwrap();
                    (
                        compile_wasi_p2_with_modules(src, &modules)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                        compile_wasi_p2_with_modules_and_profile(src, &modules, Release)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                        compile_wasi_p2_with_modules_and_profile(src, &modules, Debug)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                        a.wasm().to_vec(),
                        report,
                        compile_wasi_p2(src).unwrap().wasm().to_vec(),
                        compile_wasi_p2_with_profile(src, Release)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                        compile_wasi_p2_with_profile(src, Debug)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                    )
                }
                _ => {
                    let (a, report) =
                        compile_wasi_p3_with_modules_profile_and_lowering(src, &modules, Debug)
                            .unwrap();
                    (
                        compile_wasi_p3_with_modules(src, &modules)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                        compile_wasi_p3_with_modules_and_profile(src, &modules, Release)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                        compile_wasi_p3_with_modules_and_profile(src, &modules, Debug)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                        a.wasm().to_vec(),
                        report,
                        compile_wasi_p3(src).unwrap().wasm().to_vec(),
                        compile_wasi_p3_with_profile(src, Release)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                        compile_wasi_p3_with_profile(src, Debug)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                    )
                }
            };
            let verify = match t {
                1 => verify_wasi_p1,
                2 => verify_wasi_p2,
                _ => verify_wasi_p3,
            };
            for b in [&default, &explicit, &debug, &plain, &plain_debug] {
                verify(b).unwrap();
            }
            assert_eq!(default, explicit);
            assert_eq!(plain, plain_release);
            // Legacy Release policy folds the constant expressions but may
            // retain their local assignments. Preserve those bytes rather
            // than adding a new optimizer as part of profile routing.
            assert_eq!(debug, debug_lowered);
            assert_policy_only_changed(&explicit, &debug);
            let effect = report.effect.unwrap();
            assert_eq!(effect.bytes, 14);
            assert_eq!(
                effect.destination,
                if src == FILE {
                    "file \"output.txt\""
                } else {
                    "stdout"
                }
            );
        }
    }
}

#[test]
fn wasi_profiles_opaque_proofs_and_unsupported_sources_fail_closed() {
    for profile in [Release, Debug] {
        let annotated = FILE.replace(
            "async fn main",
            "#[expect(no_alloc,no_suspend,computation)] async fn main",
        );
        let hard = FILE.replace("async fn main", "#[require(no_alloc)] async fn main");
        let hard_suspend = FILE.replace("async fn main", "#[require(no_suspend)] async fn main");
        let hard_computation =
            FILE.replace("async fn main", "#[require(computation)] async fn main");
        for t in 1..=3 {
            let (evidence, annotated_bytes, plain_bytes) = match t {
                1 => {
                    let a = compile_wasi_p1_with_profile(&annotated, profile).unwrap();
                    (
                        a.optimization_report().to_vec(),
                        a.wasm().to_vec(),
                        compile_wasi_p1_with_profile(FILE, profile)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                    )
                }
                2 => {
                    let a = compile_wasi_p2_with_profile(&annotated, profile).unwrap();
                    (
                        a.optimization_report().to_vec(),
                        a.wasm().to_vec(),
                        compile_wasi_p2_with_profile(FILE, profile)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                    )
                }
                _ => {
                    let a = compile_wasi_p3_with_profile(&annotated, profile).unwrap();
                    (
                        a.optimization_report().to_vec(),
                        a.wasm().to_vec(),
                        compile_wasi_p3_with_profile(FILE, profile)
                            .unwrap()
                            .wasm()
                            .to_vec(),
                    )
                }
            };
            assert_eq!(annotated_bytes, plain_bytes);
            assert!(
                evidence
                    .iter()
                    .any(|e| e.property == "no_alloc" && e.status == OptimizationStatus::Unknown)
            );
            assert!(evidence.iter().any(|e|e.property=="computation"&&e.status==OptimizationStatus::Unknown));
            assert!(evidence.iter().any(|e| e.property == "no_suspend"
                && e.status
                    == if t == 3 {
                        OptimizationStatus::Retained
                    } else {
                        OptimizationStatus::Unknown
                    }));
            for src in [
                &hard,
                &hard_suspend,
                &hard_computation,
                "fn main()->u64{return 42;}",
                &HELLO.replace("await ", ""),
                &FILE.replace("output.txt", "../output.txt"),
            ] {
                let rejected = match t {
                    1 => compile_wasi_p1_with_profile(src, profile).is_err(),
                    2 => compile_wasi_p2_with_profile(src, profile).is_err(),
                    _ => compile_wasi_p3_with_profile(src, profile).is_err(),
                };
                assert!(rejected, "{t} {profile:?} {src}");
            }
        }
    }
}

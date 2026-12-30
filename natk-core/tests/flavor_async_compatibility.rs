use natk_core::{
    Artifact, BuildProfile, STANDARD_MODULES, SourceModule, Value,
    compile_with_modules_and_profile, execute_with_input, execute_with_input_and_report,
    verify_artifact,
};

const PRODUCTION: &str = include_str!("../../library/std/io/input.nk");
fn annotated() -> String {
    PRODUCTION.to_owned()
}
fn unannotated() -> String {
    // This comparison is deliberately stricter than merely disabling
    // costs: original async source without declarations must retain
    // byte-identical output after the real contracts are checked.
    let mut source = PRODUCTION.to_owned();
    for attr in [
        "#[flavor(stable_read,input,trusted_abi)]",
        "#[flavor(stable_read_keyed,input,at,trusted_abi)]",
        "#[flavor(stable_read,input,verified)]",
        "#[flavor(stable_read_keyed,input,at,verified)]",
        "#[flavor_cost(core_memoryless,8,1)]",
        "#[flavor_cost(core_memoryless,12,1)]",
    ] {
        assert_eq!(
            source.matches(attr).count(),
            1,
            "exact production annotation"
        );
        source = source.replace(attr, "");
    }
    source
}
fn compile(
    src: &str,
    lib: &str,
    profile: BuildProfile,
) -> Result<Artifact, Vec<natk_core::Diagnostic>> {
    let registry = STANDARD_MODULES
        .iter()
        .map(|m| SourceModule {
            path: m.path,
            source: if m.path == "std::io::input" {
                lib
            } else {
                m.source
            },
        })
        .collect::<Vec<_>>();
    compile_with_modules_and_profile(src, &registry, profile)
}
const USE: &str = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::length;
use std::io::input::byte;
use std::io::input::release;
fn read(s:&Input)->u64{let a:u64=byte(&s,0);let b:u64=byte(&s,0);return a+b+length(&s);}
fn consume_sync(acquired:Open,n:u64)->u64{match acquired{Open::Ok(s)=>{let v:u64=read(&s);release(s);return v+n;},Open::Err(e)=>{return e;},}}
"#;
const PENDING: &str = r#"
async fn main()->u64{let acquired:Open=acquire();let n:u64=await test::pending_once(2);
match acquired{Open::Ok(s)=>{let v:u64=read(&s);release(s);return v+n;},Open::Err(e)=>{return e;},}}
"#;
const INLINE: &str = r#"
async fn step(n:u64)->u64{return await test::pending_once(n);}
async fn main()->u64{let acquired:Open=acquire();let n:u64=await step(2);return consume_sync(acquired,n);}
"#;
const READY: &str = r#"
async fn consume(acquired:Open)->u64{match acquired{Open::Ok(s)=>{let v:u64=read(&s);release(s);return v+2;},Open::Err(e)=>{return e;},}}
async fn main()->u64{let acquired:Open=acquire();return await consume(acquired);}
"#;

#[test]
fn same_input_abi_async_contracts_are_verified_but_calls_retained() {
    let lib = annotated();
    for (body, pending) in [(PENDING, true), (INLINE, true), (READY, false)] {
        let src = format!("{USE}{body}");
        for profile in [BuildProfile::Release, BuildProfile::Debug] {
            let before = compile(&src, &unannotated(), profile);
            let after = compile(&src, &lib, profile);
            match before {
                Ok(before) => {
                    let after = after.unwrap();
                    assert_eq!(
                        before.wasm(),
                        after.wasm(),
                        "async Flavor validation does not alter code"
                    );
                    verify_artifact(&after).unwrap();
                    if pending {
                        let (v, r) =
                            execute_with_input_and_report(&after, 100000, vec![7, 8, 9]).unwrap();
                        assert_eq!(v, Value::U64(19));
                        assert_eq!(r.pending, 1);
                        assert!(execute_with_input_and_report(&after, 100000, vec![]).is_err());
                    } else {
                        assert_eq!(
                            execute_with_input(&after, 100000, vec![7, 8, 9]).unwrap(),
                            Value::U64(19)
                        );
                        assert!(execute_with_input(&after, 100000, vec![]).is_err());
                    }
                }
                Err(before) => {
                    assert_eq!(
                        profile,
                        BuildProfile::Debug,
                        "release baseline must work: {before:?}"
                    );
                    let after = after.unwrap_err();
                    assert_eq!(
                        before, after,
                        "already unsupported profile retains same diagnostics"
                    );
                }
            }
        }
    }
}
#[test]
fn forged_flavor_on_async_module_is_not_silently_ignored() {
    let src = format!("{USE}{PENDING}");
    for broken in [
        annotated().replace(
            "stable_read_keyed,input,at,trusted_abi",
            "stable_read_keyed,input,at,verified",
        ),
        annotated().replace(
            "return byte_host(&input,at);",
            "return byte_host(&input,0);",
        ),
        annotated().replace("core_memoryless,12,1", "unknown_target,12,1"),
    ] {
        let diagnostics = compile(&src, &broken, BuildProfile::Release).unwrap_err();
        assert!(
            diagnostics.iter().any(|d| d.message.contains("Flavor")),
            "{diagnostics:?}"
        );
    }
    let with_stmt = src.replace(
        "let n:u64=await",
        "#[flavor(stable_read,s,verified)] let n:u64=await",
    );
    let diagnostics = compile(&with_stmt, &annotated(), BuildProfile::Release).unwrap_err();
    assert!(
        diagnostics.iter().any(|d| d.message.contains("Flavor")),
        "{diagnostics:?}"
    );
}

#[test]
fn other_target_standard_io_does_not_import_core_input_flavor() {
    use natk_core::{
        compile_wasi_p1_with_modules_and_profile, compile_wasi_p2_with_modules_and_profile,
        compile_wasi_p3_with_modules_and_profile,
    };
    let lib = unannotated();
    let registry = STANDARD_MODULES
        .iter()
        .map(|m| SourceModule {
            path: m.path,
            source: if m.path == "std::io::input" {
                &lib
            } else {
                m.source
            },
        })
        .collect::<Vec<_>>();
    let hello = include_str!("../../examples/codes/hello-world.nk");
    for profile in [BuildProfile::Release, BuildProfile::Debug] {
        let before =
            compile_wasi_p1_with_modules_and_profile(hello, STANDARD_MODULES, profile).unwrap();
        let after = compile_wasi_p1_with_modules_and_profile(hello, &registry, profile).unwrap();
        assert_eq!(before.wasm(), after.wasm());
        let before =
            compile_wasi_p2_with_modules_and_profile(hello, STANDARD_MODULES, profile).unwrap();
        let after = compile_wasi_p2_with_modules_and_profile(hello, &registry, profile).unwrap();
        assert_eq!(before.wasm(), after.wasm());
        let before =
            compile_wasi_p3_with_modules_and_profile(hello, STANDARD_MODULES, profile).unwrap();
        let after = compile_wasi_p3_with_modules_and_profile(hello, &registry, profile).unwrap();
        assert_eq!(before.wasm(), after.wasm());
    }
    for core_backing in [
        include_str!("../../examples/codes/input-checksum.nk"),
        include_str!("../../examples/codes/storage.nk"),
    ] {
        for errors in [
            compile_wasi_p1_with_modules_and_profile(
                core_backing,
                STANDARD_MODULES,
                BuildProfile::Release,
            )
            .unwrap_err(),
            compile_wasi_p2_with_modules_and_profile(
                core_backing,
                STANDARD_MODULES,
                BuildProfile::Release,
            )
            .unwrap_err(),
            compile_wasi_p3_with_modules_and_profile(
                core_backing,
                STANDARD_MODULES,
                BuildProfile::Release,
            )
            .unwrap_err(),
        ] {
            assert!(
                errors.iter().any(|d| d.message.contains("Flavor")),
                "{errors:?}"
            );
        }
    }
}

//! Real ordinary compiler artifact trap provenance. No Web callback rewriting
//! is assumed by this first slice: stack-mode bytes must remain identical.
use natk_core::{
    BuildProfile, RuntimeTrapReason, STANDARD_MODULES, SourceModule,
    compile_with_modules_and_profile, compile_with_runtime_trap_sites, execute,
};
use wasmparser::{Operator, Parser, Payload};

fn actual_unreachable(bytes: &[u8], index: u32, offset: usize) -> bool {
    let mut ordinal = 0;
    for payload in Parser::new(0).parse_all(bytes) {
        let Payload::CodeSectionEntry(body) = payload.unwrap() else {
            continue;
        };
        if ordinal == index {
            let mut reader = body.get_operators_reader().unwrap();
            while !reader.eof() {
                let at = reader.original_position();
                let op = reader.read().unwrap();
                if at == offset {
                    return matches!(op, Operator::Unreachable);
                }
            }
        }
        ordinal += 1;
    }
    false
}

#[test]
fn verified_overflow_site_has_exact_final_operator_and_unchanged_wasm() {
    let source = "fn add(a:u64,b:u64)->u64{a+b}fn main()->u64{add(18446744073709551615,1)}";
    for profile in [BuildProfile::Release, BuildProfile::Debug] {
        let ordinary = compile_with_modules_and_profile(source, STANDARD_MODULES, profile).unwrap();
        let (artifact, sites) =
            compile_with_runtime_trap_sites(source, STANDARD_MODULES, profile).unwrap();
        assert_eq!(artifact.wasm(), ordinary.wasm());
        assert_eq!(
            artifact.optimization_report(),
            ordinary.optimization_report()
        );
        assert!(execute(&artifact, 100_000).is_err());
        assert_eq!(sites.len(), 1);
        let site = &sites[0];
        assert_eq!(site.id, 1);
        assert_eq!(site.reason, RuntimeTrapReason::Overflow);
        assert_eq!(site.source_module, "<entry>");
        assert_eq!(&source[site.source_span.start..site.source_span.end], "a+b");
        assert!(actual_unreachable(
            artifact.wasm(),
            site.function_index,
            site.wasm_offset
        ));
    }
}

#[test]
fn bounds_and_unsigned_negation_are_distinct_verified_sites() {
    for (source, reason, fragment) in [
        (
            "fn at(s:str16,i:u64)->u64{s[i]}fn main()->u64{at(\"竹\",3)}",
            RuntimeTrapReason::Bounds,
            "s[i]",
        ),
        (
            "fn neg(n:u64)->u64{-n}fn main()->u64{neg(1)}",
            RuntimeTrapReason::Overflow,
            "-n",
        ),
    ] {
        let (artifact, sites) =
            compile_with_runtime_trap_sites(source, STANDARD_MODULES, BuildProfile::Release)
                .unwrap();
        assert!(execute(&artifact, 100_000).is_err());
        assert_eq!(sites.len(), 1);
        let site = &sites[0];
        assert_eq!(site.reason, reason);
        assert_eq!(
            &source[site.source_span.start..site.source_span.end],
            fragment
        );
        assert!(actual_unreachable(
            artifact.wasm(),
            site.function_index,
            site.wasm_offset
        ));
    }
}

#[test]
fn compaction_remaps_actual_live_function_and_drops_eliminated_checks() {
    let source = "fn dead(n:u64)->u64{n+1}fn live(n:u64)->u64{n+2}fn main()->u64{live(40)}";
    let (release, sites) =
        compile_with_runtime_trap_sites(source, STANDARD_MODULES, BuildProfile::Release).unwrap();
    assert_eq!(sites.len(), 1);
    assert_eq!(
        &source[sites[0].source_span.start..sites[0].source_span.end],
        "n+2"
    );
    assert!(actual_unreachable(
        release.wasm(),
        sites[0].function_index,
        sites[0].wasm_offset
    ));
    let (debug, debug_sites) =
        compile_with_runtime_trap_sites(source, STANDARD_MODULES, BuildProfile::Debug).unwrap();
    assert_eq!(debug_sites.len(), 2);
    assert_ne!(sites[0].function_index, debug_sites[1].function_index);
    assert!(actual_unreachable(
        debug.wasm(),
        debug_sites[1].function_index,
        debug_sites[1].wasm_offset
    ));
    let (_, folded) = compile_with_runtime_trap_sites(
        "fn main()->u64{40+2}",
        STANDARD_MODULES,
        BuildProfile::Release,
    )
    .unwrap();
    assert!(folded.is_empty());
}

#[test]
fn linked_source_location_uses_actual_module_not_root_offset() {
    let helper = "pub fn add(n:u64)->u64{n+1}";
    let modules = [SourceModule {
        path: "math",
        source: helper,
    }];
    let source = "use math::add;fn main()->u64{add(18446744073709551615)}";
    let (artifact, sites) =
        compile_with_runtime_trap_sites(source, &modules, BuildProfile::Release).unwrap();
    assert_eq!(sites.len(), 1);
    let site = &sites[0];
    assert_eq!(site.source_module, "math");
    assert_eq!(&helper[site.source_span.start..site.source_span.end], "n+1");
    assert!(actual_unreachable(
        artifact.wasm(),
        site.function_index,
        site.wasm_offset
    ));
}

#[test]
fn runtime_reporting_does_not_bypass_required_optimization_or_host_policy() {
    let required = "#[require(overflow_check)]fn main()->u64{let mut x:u64=40;x+2}";
    assert!(
        compile_with_runtime_trap_sites(required, STANDARD_MODULES, BuildProfile::Release).is_err()
    );
    let io = include_str!("../../examples/codes/hello-world.nk");
    let error =
        compile_with_runtime_trap_sites(io, STANDARD_MODULES, BuildProfile::Release).unwrap_err();
    assert!(error.iter().any(|d| d.message.contains("ordinary pure")));
    let source =
        "enum E{A(u64),B}fn main()->u64{match E::A(42){E::A(n)=>{return n;},E::B=>{return 0;},}}";
    let (_, sites) =
        compile_with_runtime_trap_sites(source, STANDARD_MODULES, BuildProfile::Debug).unwrap();
    assert!(
        sites.is_empty(),
        "structural unreachable must not be reported as checked failure"
    );
}

#[test]
fn compiler_owned_web_callback_remaps_live_calls_and_fallback_traps() {
    use natk_core::{RuntimeReportingMode, compile_web_runtime_diagnostics, verify_memoryless};
    use wasmi::{Caller, Config, Engine, Linker, Module, Store};
    let source =
        "fn dead(n:u64)->u64{n+1}fn add(n:u64)->u64{n+2}fn main()->u64{add(18446744073709551615)}";
    let ordinary =
        compile_with_modules_and_profile(source, STANDARD_MODULES, BuildProfile::Release).unwrap();
    let stack = compile_web_runtime_diagnostics(
        source,
        STANDARD_MODULES,
        BuildProfile::Release,
        RuntimeReportingMode::Stack,
    )
    .unwrap();
    let callback = compile_web_runtime_diagnostics(
        source,
        STANDARD_MODULES,
        BuildProfile::Release,
        RuntimeReportingMode::default(),
    )
    .unwrap();
    assert_eq!(stack.wasm(), ordinary.wasm());
    assert_eq!(callback.reporting_mode(), RuntimeReportingMode::Callback);
    assert!(callback.wasm().len() > ordinary.wasm().len());
    assert!(
        verify_memoryless(callback.wasm()).is_err(),
        "ordinary ABI must reject callback import"
    );
    let site = &callback.trap_sites()[0];
    assert_eq!(
        site.function_index,
        stack.trap_sites()[0].function_index + 1
    );
    assert_eq!(site.source_span, stack.trap_sites()[0].source_span);
    assert!(
        actual_unreachable(callback.wasm(), site.function_index - 1, site.wasm_offset),
        "code-body ordinal offset"
    );
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, callback.wasm()).unwrap();
    let mut store = Store::new(&engine, Vec::<i32>::new());
    store.set_fuel(100_000).unwrap();
    let mut linker = Linker::new(&engine);
    // Deliberately returning host callback: the compiler-generated fallback
    // unreachable must still trap after observing precisely the site ID.
    linker
        .func_wrap(
            "natk.runtime.diagnostics.v1",
            "panic",
            |mut caller: Caller<'_, Vec<i32>>, id: i32| caller.data_mut().push(id),
        )
        .unwrap();
    let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
    assert!(
        instance
            .get_typed_func::<(), i64>(&store, "_start")
            .unwrap()
            .call(&mut store, ())
            .is_err()
    );
    assert_eq!(store.data().as_slice(), &[site.id as i32]);
}

#[test]
fn callback_scope_conflicting_with_required_call_elimination_is_rejected() {
    use natk_core::{RuntimeReportingMode, compile_web_runtime_diagnostics};
    let source = "#[require(call)]fn main()->u64{let mut n:u64=18446744073709551615;n+1}";
    assert!(
        compile_web_runtime_diagnostics(
            source,
            STANDARD_MODULES,
            BuildProfile::Release,
            RuntimeReportingMode::Stack
        )
        .is_ok()
    );
    let error = compile_web_runtime_diagnostics(
        source,
        STANDARD_MODULES,
        BuildProfile::Release,
        RuntimeReportingMode::Callback,
    )
    .unwrap_err();
    assert!(error.iter().any(|d|d.message.contains("required optimization")&&d.message.contains("reporting")));
}

#[test]
fn compiler_web_callback_adds_no_import_when_checks_are_eliminated() {
    use natk_core::{RuntimeReportingMode, compile_web_runtime_diagnostics, verify_memoryless};
    let source = "fn main()->u64{40+2}";
    let ordinary =
        compile_with_modules_and_profile(source, STANDARD_MODULES, BuildProfile::Release).unwrap();
    let callback = compile_web_runtime_diagnostics(
        source,
        STANDARD_MODULES,
        BuildProfile::Release,
        RuntimeReportingMode::Callback,
    )
    .unwrap();
    assert_eq!(callback.wasm(), ordinary.wasm());
    assert!(callback.trap_sites().is_empty());
    assert!(verify_memoryless(callback.wasm()).is_ok());
}

#[test]
fn callback_success_and_two_distinct_failure_sites() {
    use natk_core::{RuntimeReportingMode, compile_web_runtime_diagnostics};
    use wasmi::{Caller, Config, Engine, Linker, Module, Store};
    let run = |source: &str, fail: bool| {
        let artifact = compile_web_runtime_diagnostics(
            source,
            STANDARD_MODULES,
            BuildProfile::Release,
            RuntimeReportingMode::Callback,
        )
        .unwrap();
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, artifact.wasm()).unwrap();
        let mut store = Store::new(&engine, Vec::<i32>::new());
        store.set_fuel(100_000).unwrap();
        let mut linker = Linker::new(&engine);
        linker
            .func_wrap(
                "natk.runtime.diagnostics.v1",
                "panic",
                |mut caller: Caller<'_, Vec<i32>>, id: i32| caller.data_mut().push(id),
            )
            .unwrap();
        let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
        let result = instance
            .get_typed_func::<(), i64>(&store, "_start")
            .unwrap()
            .call(&mut store, ());
        if fail {
            assert!(result.is_err());
            assert_eq!(artifact.trap_sites().len(), 2);
            assert_eq!(artifact.trap_sites()[0].reason, RuntimeTrapReason::Overflow);
            assert_eq!(artifact.trap_sites()[1].reason, RuntimeTrapReason::Bounds);
            assert_eq!(
                store.data().as_slice(),
                &[artifact.trap_sites()[1].id as i32]
            );
        } else {
            assert_eq!(result.unwrap(), 42);
            assert!(store.data().is_empty());
            assert_eq!(artifact.trap_sites().len(), 1);
        }
    };
    run("fn add(n:u64)->u64{n+2}fn main()->u64{add(40)}", false);
    run(
        "fn choose(n:u64)->u64{let s:str16=\"a\";if n==0{let mut x:u64=18446744073709551615;return x+1;}else{return s[n];}}fn main()->u64{choose(3)}",
        true,
    );
}

#[test]
fn actual_browser_runtime_fixtures() {
    use natk_core::{RuntimeReportingMode, compile_web_runtime_diagnostics};
    // Explicitly requested local evidence only, never a default output or cache.
    let evidence =
        std::env::var_os("NATK_RUNTIME_DIAGNOSTIC_EVIDENCE").map(std::path::PathBuf::from);
    for (label, source, mode) in [
        (
            "overflow-callback",
            "fn add(a:u64,b:u64)->u64{a+b}fn main()->u64{add(18446744073709551615,1)}",
            RuntimeReportingMode::Callback,
        ),
        (
            "bounds-callback",
            "fn at(s:str16,i:u64)->u64{s[i]}fn main()->u64{at(\"竹\",3)}",
            RuntimeReportingMode::Callback,
        ),
        (
            "overflow-stack",
            "fn add(a:u64,b:u64)->u64{a+b}fn main()->u64{add(18446744073709551615,1)}",
            RuntimeReportingMode::Stack,
        ),
    ] {
        let artifact =
            compile_web_runtime_diagnostics(source, STANDARD_MODULES, BuildProfile::Release, mode)
                .unwrap();
        assert_eq!(artifact.trap_sites().len(), 1);
        println!(
            "{label}: {} Wasm bytes; verified trap {:?}",
            artifact.wasm().len(),
            artifact.trap_sites()[0]
        );
        if let Some(root) = &evidence {
            use std::io::Write;
            fn write_new(path: &std::path::Path, data: &[u8]) {
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path)
                    .unwrap()
                    .write_all(data)
                    .unwrap();
            }
            write_new(&root.join(format!("{label}.wasm")), artifact.wasm());
            write_new(&root.join(format!("{label}.nk")), source.as_bytes());
            let mut rows = String::new();
            for site in artifact.trap_sites() {
                use std::fmt::Write;
                writeln!(
                    &mut rows,
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    site.id,
                    site.function_index,
                    site.wasm_offset,
                    site.reason as u8,
                    site.source_module,
                    site.source_span.start,
                    site.source_span.end
                )
                .unwrap();
            }
            write_new(&root.join(format!("{label}.sites.tsv")), rows.as_bytes());
        }
    }
}

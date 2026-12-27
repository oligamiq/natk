use natk_core::{compile_wasi_p2, verify_wasi_p2};
use wasmparser::{Encoding, Parser, Payload};
const SOURCE: &str = include_str!("../../examples/codes/hello-world.nk");
#[test]
fn actual_source_driven_native_p2_component() {
    let art = compile_wasi_p2(SOURCE).unwrap();
    verify_wasi_p2(art.wasm()).unwrap();
    let changed = compile_wasi_p2(&SOURCE.replace("Hello, world!", "竹")).unwrap();
    assert_ne!(art.wasm(), changed.wasm());
    assert!(matches!(
        Parser::new(0)
            .parse_all(art.wasm())
            .next()
            .unwrap()
            .unwrap(),
        Payload::Version {
            encoding: Encoding::Component,
            ..
        }
    ));
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    for section in Parser::new(0).parse_all(art.wasm()) {
        match section.unwrap() {
            Payload::ComponentImportSection(s) => {
                for i in s {
                    imports.push(i.unwrap().name.name);
                }
            }
            Payload::ComponentExportSection(s) => {
                for e in s {
                    exports.push(e.unwrap().name.name);
                }
            }
            _ => {}
        }
    }
    assert_eq!(
        imports,
        [
            "wasi:io/error@0.2.12",
            "wasi:io/poll@0.2.12",
            "wasi:io/streams@0.2.12",
            "wasi:cli/stdout@0.2.12"
        ]
    );
    assert_eq!(exports, ["wasi:cli/run@0.2.12"]);
}
#[test]
fn invalid_p2_source_is_rejected() {
    for src in [
        "fn main()->u64{return 42;}".to_owned(),
        SOURCE.replace("await ", ""),
        SOURCE.replace("let mut out", "let out"),
        SOURCE.replace("Hello, world!", "12345678901234567"),
    ] {
        assert!(compile_wasi_p2(&src).is_err(), "{src}");
    }
}

#[test]
fn actual_lowered_core_permit_wait_flush_and_resource_settlement() {
    use wasmi::{Caller, Config, Engine, Linker, Memory, Module, Store};
    #[derive(Default)]
    struct State {
        memory: Option<Memory>,
        permits: Vec<i64>,
        permit: u64,
        bytes: Vec<u8>,
        writes: usize,
        polls: usize,
        flushes: usize,
        live_stream: bool,
        live_poll: bool,
        live_error: bool,
        error_drops: usize,
        stream_drops: usize,
        fail_write: Option<usize>,
        fail_flush: bool,
    }
    fn result(ctx: &mut Caller<'_, State>, ptr: i32, kind: i64, check: bool) {
        let memory = ctx.data().memory.unwrap();
        let mut data = [0u8; 16];
        if kind >= 0 {
            if check {
                data[8..16].copy_from_slice(&(kind as u64).to_le_bytes());
            }
        } else {
            data[0] = 1;
            let offset = if check { 8 } else { 4 };
            if kind == -1 {
                assert!(!ctx.data().live_error);
                ctx.data_mut().live_error = true;
                data[offset + 4..offset + 8].copy_from_slice(&3u32.to_le_bytes());
            } else {
                data[offset] = 1;
            } // closed/no payload
        }
        memory.write(ctx, ptr as usize, &data).unwrap();
    }
    let art = compile_wasi_p2(SOURCE).unwrap();
    let modules: Vec<_> = Parser::new(0)
        .parse_all(art.wasm())
        .filter_map(|p| match p.unwrap() {
            Payload::ModuleSection {
                unchecked_range, ..
            } => Some(&art.wasm()[unchecked_range]),
            _ => None,
        })
        .collect();
    assert_eq!(modules.len(), 2);
    for (permits, fail_write, fail_flush, expected, failed, polls, flushes, error_drops) in [
        (
            vec![0, 3, 2, 9],
            None,
            false,
            b"Hello, world!\n".as_slice(),
            0,
            1,
            1,
            0,
        ),
        (vec![3, -1], None, false, b"Hel".as_slice(), 1, 0, 0, 1),
        (vec![3, 11], Some(2), false, b"Hel".as_slice(), 1, 0, 0, 1),
        (
            vec![14],
            None,
            true,
            b"Hello, world!\n".as_slice(),
            1,
            0,
            1,
            1,
        ),
        (vec![3, -2], None, false, b"Hel".as_slice(), 1, 0, 0, 0),
        (vec![0, 0], None, false, b"".as_slice(), 1, 1, 1, 0),
    ] {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let memory_module = Module::new(&engine, modules[0]).unwrap();
        let program = Module::new(&engine, modules[1]).unwrap();
        let mut store = Store::new(
            &engine,
            State {
                permits,
                fail_write,
                fail_flush,
                ..State::default()
            },
        );
        store.set_fuel(100_000).unwrap();
        let mut linker = Linker::<State>::new(&engine);
        let memory_instance = linker
            .instantiate_and_start(&mut store, &memory_module)
            .unwrap();
        let memory = memory_instance
            .get_export(&store, "memory")
            .unwrap()
            .into_memory()
            .unwrap();
        store.data_mut().memory = Some(memory);
        linker.define("", "memory", memory).unwrap();
        linker
            .func_wrap("", "get", |mut ctx: Caller<'_, State>| -> i32 {
                assert!(!ctx.data().live_stream);
                ctx.data_mut().live_stream = true;
                1
            })
            .unwrap();
        linker
            .func_wrap(
                "",
                "check",
                |mut ctx: Caller<'_, State>, handle: i32, ptr: i32| {
                    assert_eq!(handle, 1);
                    assert!(ctx.data().live_stream);
                    let value = ctx.data_mut().permits.remove(0);
                    ctx.data_mut().permit = value.max(0) as u64;
                    result(&mut ctx, ptr, value, true);
                },
            )
            .unwrap();
        linker
            .func_wrap(
                "",
                "write",
                |mut ctx: Caller<'_, State>, handle: i32, ptr: i32, len: i32, ret: i32| {
                    assert_eq!(handle, 1);
                    assert!(len > 0 && len as u64 <= ctx.data().permit);
                    let state = ctx.data_mut();
                    state.writes += 1;
                    state.permit = 0;
                    if state.fail_write == Some(state.writes) {
                        result(&mut ctx, ret, -1, false);
                        return;
                    }
                    let mut buf = vec![0; len as usize];
                    ctx.data()
                        .memory
                        .unwrap()
                        .read(&ctx, ptr as usize, &mut buf)
                        .unwrap();
                    ctx.data_mut().bytes.extend_from_slice(&buf);
                    result(&mut ctx, ret, 0, false);
                },
            )
            .unwrap();
        linker
            .func_wrap(
                "",
                "flush",
                |mut ctx: Caller<'_, State>, handle: i32, ret: i32| {
                    assert_eq!(handle, 1);
                    ctx.data_mut().flushes += 1;
                    let fail = ctx.data().fail_flush;
                    result(&mut ctx, ret, if fail { -1 } else { 0 }, false);
                },
            )
            .unwrap();
        linker
            .func_wrap(
                "",
                "subscribe",
                |mut ctx: Caller<'_, State>, handle: i32| -> i32 {
                    assert_eq!(handle, 1);
                    assert!(!ctx.data().live_poll);
                    ctx.data_mut().live_poll = true;
                    2
                },
            )
            .unwrap();
        linker
            .func_wrap("", "block", |mut ctx: Caller<'_, State>, handle: i32| {
                assert_eq!(handle, 2);
                assert!(ctx.data().live_poll);
                ctx.data_mut().polls += 1;
            })
            .unwrap();
        linker
            .func_wrap(
                "",
                "pollable-drop",
                |mut ctx: Caller<'_, State>, handle: i32| {
                    assert_eq!(handle, 2);
                    assert!(ctx.data().live_poll);
                    ctx.data_mut().live_poll = false;
                },
            )
            .unwrap();
        linker
            .func_wrap(
                "",
                "error-drop",
                |mut ctx: Caller<'_, State>, handle: i32| {
                    assert_eq!(handle, 3);
                    assert!(ctx.data().live_error);
                    ctx.data_mut().live_error = false;
                    ctx.data_mut().error_drops += 1;
                },
            )
            .unwrap();
        linker
            .func_wrap(
                "",
                "stream-drop",
                |mut ctx: Caller<'_, State>, handle: i32| {
                    assert_eq!(handle, 1);
                    assert!(
                        ctx.data().live_stream && !ctx.data().live_poll && !ctx.data().live_error
                    );
                    ctx.data_mut().live_stream = false;
                    ctx.data_mut().stream_drops += 1;
                },
            )
            .unwrap();
        let instance = linker.instantiate_and_start(&mut store, &program).unwrap();
        let result = instance
            .get_typed_func::<(), i32>(&store, "run")
            .unwrap()
            .call(&mut store, ())
            .unwrap();
        let state = store.data();
        assert_eq!(result, failed);
        assert_eq!(state.bytes, expected);
        assert_eq!(
            (
                state.polls,
                state.flushes,
                state.error_drops,
                state.stream_drops
            ),
            (polls, flushes, error_drops, 1)
        );
        assert!(!state.live_stream && !state.live_poll && !state.live_error);
    }
}

#[test]
#[ignore = "requires installed Wasmtime preview2 CLI"]
fn real_p2_default_run_output_and_failure() {
    use std::{
        fs,
        process::{Command, Stdio},
    };
    let path = std::env::temp_dir().join(format!(
        "natk-p2-{}-{}.wasm",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    for (src, expected) in [
        (SOURCE.to_owned(), b"Hello, world!\n".to_vec()),
        (
            SOURCE
                .replace("Hello, world!", "竹")
                .replace("Ok, Err(u64)", "Err(u64), Ok"),
            "竹\n".as_bytes().to_vec(),
        ),
        (SOURCE.replace("Hello, world!\\n", ""), vec![]),
        (
            SOURCE.replace("Hello, world!\\n", "a\\0\\\"\\\\b"),
            b"a\0\"\\b".to_vec(),
        ),
    ] {
        fs::write(&path, compile_wasi_p2(&src).unwrap().wasm()).unwrap();
        let output = Command::new("wasmtime")
            .arg("run")
            .arg(&path)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, expected);
    }
    #[cfg(target_os = "linux")]
    {
        fs::write(&path, compile_wasi_p2(SOURCE).unwrap().wasm()).unwrap();
        let full = fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let output = Command::new("wasmtime")
            .arg("run")
            .arg(&path)
            .stdout(Stdio::from(full))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stderr.is_empty(), "{output:?}");
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn p2_and_p1_p3_core_profiles_do_not_validate_as_each_other() {
    use natk_core::{
        compile, compile_wasi_p1, compile_wasi_p3, verify_memoryless, verify_wasi_p1,
        verify_wasi_p3,
    };
    let p2 = compile_wasi_p2(SOURCE).unwrap();
    assert!(verify_wasi_p1(p2.wasm()).is_err());
    assert!(verify_wasi_p3(p2.wasm()).is_err());
    assert!(verify_memoryless(p2.wasm()).is_err());
    assert!(verify_wasi_p2(compile(SOURCE).unwrap().wasm()).is_err());
    assert!(verify_wasi_p2(compile_wasi_p1(SOURCE).unwrap().wasm()).is_err());
    assert!(verify_wasi_p2(compile_wasi_p3(SOURCE).unwrap().wasm()).is_err());
}

#[test]
fn empty_p2_source_uses_no_write_permit_or_flush() {
    // Verify the compiler specializes the known empty input to an early
    // success before check/write/flush in the actual core body.
    let art = compile_wasi_p2(&SOURCE.replace("Hello, world!\\n", "")).unwrap();
    let mut early_return = false;
    for p in Parser::new(0).parse_all(art.wasm()) {
        if let Payload::CodeSectionEntry(body) = p.unwrap() {
            let ops: Vec<_> = body
                .get_operators_reader()
                .unwrap()
                .into_iter()
                .map(Result::unwrap)
                .collect();
            if matches!(
                ops.as_slice(),
                [
                    wasmparser::Operator::I32Const { value: 0 },
                    wasmparser::Operator::End
                ]
            ) {
                early_return = true;
            }
        }
    }
    assert!(early_return, "empty operation must omit write/flush body");
}

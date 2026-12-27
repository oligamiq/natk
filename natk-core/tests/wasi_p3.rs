use natk_core::compile_wasi_p3;
use wasmparser::{Encoding, Parser, Payload};
const SOURCE: &str = include_str!("../../examples/codes/hello-world.nk");

#[test]
fn native_component_is_generated_from_source_not_prebuilt() {
    let artifact = compile_wasi_p3(SOURCE).unwrap();
    let changed = compile_wasi_p3(&SOURCE.replace("Hello, world!", "竹")).unwrap();
    assert_ne!(artifact.wasm(), changed.wasm());
    let first = Parser::new(0)
        .parse_all(artifact.wasm())
        .next()
        .unwrap()
        .unwrap();
    assert!(matches!(
        first,
        Payload::Version {
            encoding: Encoding::Component,
            ..
        }
    ));
}

#[test]
fn p3_target_rejects_unsupported_or_invalid_programs() {
    for src in [
        "fn main()->u64{return 42;}".to_string(),
        SOURCE.replace("async fn", "fn"),
        SOURCE.replace("await ", ""),
        SOURCE.replace("stdout()?", "stdout()"),
        SOURCE.replace("Hello, world!", "12345678901234567"),
    ] {
        assert!(compile_wasi_p3(&src).is_err(), "{src}");
    }
}

#[test]
fn native_p3_shape_and_strict_profile_separation() {
    use natk_core::{compile, verify_artifact, verify_memoryless, verify_wasi_p3};
    let component = compile_wasi_p3(SOURCE).unwrap();
    verify_wasi_p3(component.wasm()).unwrap();
    assert!(verify_memoryless(component.wasm()).is_err());
    let core = compile(SOURCE).unwrap();
    verify_artifact(&core).unwrap();
    assert!(verify_wasi_p3(core.wasm()).is_err());
    let mut data = Vec::new();
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    for p in Parser::new(0).parse_all(component.wasm()) {
        match p.unwrap() {
            Payload::DataSection(s) => {
                for d in s {
                    data.extend_from_slice(d.unwrap().data);
                }
            }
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
    assert_eq!(data, b"Hello, world!\n");
    assert_eq!(imports, ["wasi:cli/types@0.3.0", "wasi:cli/stdout@0.3.0"]);
    assert_eq!(exports, ["wasi:cli/run@0.3.0"]);
}

#[test]
#[ignore = "requires installed WASI P3 Wasmtime CLI"]
fn real_wasmtime_default_run_variable_output_and_error() {
    use std::{
        fs,
        io::Write,
        process::{Command, Stdio},
    };
    let base = std::env::temp_dir().join(format!(
        "natk-p3-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&base).unwrap();
    let path = base.join("main.wasm");
    for (src, expected) in [
        (SOURCE.to_owned(), b"Hello, world!\n".to_vec()),
        (
            SOURCE.replace("Hello, world!", "竹"),
            "竹\n".as_bytes().to_vec(),
        ),
        (SOURCE.replace("Hello, world!\\n", ""), vec![]),
        (
            SOURCE.replace("Hello, world!\\n", "a\\0\\\"\\\\b"),
            b"a\0\"\\b".to_vec(),
        ),
    ] {
        let art = compile_wasi_p3(&src).unwrap();
        let mut file = fs::File::create(&path).unwrap();
        file.write_all(art.wasm()).unwrap();
        drop(file);
        let output = Command::new("wasmtime")
            .arg("run")
            .arg(&path)
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output);
        assert_eq!(output.stdout, expected);
    }
    #[cfg(target_os = "linux")]
    {
        let art = compile_wasi_p3(SOURCE).unwrap();
        fs::write(&path, art.wasm()).unwrap();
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
        assert!(output.stderr.is_empty(), "{:?}", output); // no trap diagnostic
        assert_eq!(output.status.code(), Some(1)); // native WASI error result, not a successful return
    }
    fs::remove_file(&path).unwrap();
    fs::remove_dir(&base).unwrap();
}

/// Inspect the actual emitted program core module, not the source template.
/// Save helpers are separated from the ordinary Ready drive functions so the
/// exact final-byte evidence can distinguish continuation writes from locals.
#[test]
fn p3_ready_drive_does_not_store_continuation_state() {
    use std::collections::BTreeMap;
    use wasmparser::{KnownCustom, Name, Operator, TypeRef};
    let file_source = r#"use core::result::IoResult; use std::fs::create; use std::io::write_all;
async fn main()->IoResult { let out=create("x.txt")?; return await write_all(out,"abc"); }"#;
    for source in [SOURCE, file_source] {
        let art = compile_wasi_p3(source).unwrap();
        let mut names = BTreeMap::new();
        let mut functions = BTreeMap::new();
        let mut index = 0;
        for p in Parser::new(0).parse_all(art.wasm()) {
            match p.unwrap() {
                Payload::Version {
                    encoding: Encoding::Module,
                    ..
                } => {
                    names.clear();
                    functions.clear();
                    index = 0;
                }
                Payload::ImportSection(s) => {
                    index += s
                        .into_imports()
                        .filter(|i| matches!(i.as_ref().unwrap().ty, TypeRef::Func(_)))
                        .count() as u32;
                }
                Payload::ExportSection(s) => {
                    for e in s {
                        let e = e.unwrap();
                        if e.name == "run" {
                            names.insert(e.index, e.name);
                        }
                    }
                }
                Payload::CodeSectionEntry(body) => {
                    let ops = body
                        .get_operators_reader()
                        .unwrap()
                        .into_iter()
                        .collect::<Result<Vec<_>, _>>()
                        .unwrap();
                    functions.insert(index, ops);
                    index += 1;
                }
                Payload::CustomSection(custom) => {
                    if let KnownCustom::Name(reader) = custom.as_known() {
                        for n in reader {
                            if let Name::Function(s) = n.unwrap() {
                                for n in s {
                                    let n = n.unwrap();
                                    names.insert(n.index, n.name);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let lookup = |name: &str| -> &[Operator<'_>] {
            let index = names
                .iter()
                .find_map(|(i, n)| (*n == name).then_some(i))
                .unwrap_or_else(|| panic!("missing function {name}"));
            functions.get(index).unwrap()
        };
        for name in ["run", "drive", "start-future"] {
            assert!(
                !lookup(name)
                    .iter()
                    .any(|op| matches!(op, Operator::GlobalSet { .. })),
                "{name} eagerly saves continuation state"
            );
        }
        for (name, save) in [("drive", "save-stream"), ("start-future", "save-future")] {
            let save_index = *names
                .iter()
                .find_map(|(i, n)| (*n == save).then_some(i))
                .expect("separate Pending-only save helper");
            let ops = lookup(name);
            let call = ops
                .iter()
                .position(
                    |op| matches!(op,Operator::Call{function_index} if *function_index==save_index),
                )
                .unwrap();
            // Canonical Pending marker -1, structured conditional, then the
            // call; no unconditional invocation from the Ready continuation.
            let guard = ops[..call]
                .iter()
                .rposition(|op| matches!(op, Operator::If { .. }))
                .unwrap();
            assert!(matches!(ops[guard - 2], Operator::I32Const { value: -1 }));
            assert!(matches!(ops[guard - 1], Operator::I32Eq));
            assert!(
                lookup(save)
                    .iter()
                    .any(|op| matches!(op, Operator::GlobalSet { .. }))
            );
        }
        if source == file_source {
            for name in ["start-stream", "opened", "synced", "start-subtask"] {
                assert!(
                    !lookup(name)
                        .iter()
                        .any(|op| matches!(op, Operator::GlobalSet { .. })),
                    "file {name} eagerly saves continuation"
                );
            }
        }
    }
}

#[test]
fn actual_p3_core_ready_partial_pending_and_cancel_settlement() {
    use std::collections::VecDeque;
    use wasmi::{Caller, Engine, Linker, Memory, Module, Store};
    #[derive(Default)]
    struct State {
        memory: Option<Memory>,
        writes: VecDeque<i32>,
        future_pending: bool,
        future_lease: bool,
        pending_write: Option<(usize, usize)>,
        bytes: Vec<u8>,
        write_live: bool,
        future_live: bool,
        active_set: bool,
        joined: Option<i32>,
        sets: usize,
        dropped_sets: usize,
        cancelled: usize,
        outcome: Option<i32>,
        bp: i32,
        calls: Vec<&'static str>,
    }
    fn transferred(ctx: &mut Caller<'_, State>, offset: usize, count: usize) {
        let mut bytes = vec![0; count];
        ctx.data()
            .memory
            .unwrap()
            .read(&*ctx, offset, &mut bytes)
            .unwrap();
        ctx.data_mut().bytes.extend(bytes);
    }
    let artifact = compile_wasi_p3(SOURCE).unwrap();
    let modules: Vec<_> = Parser::new(0)
        .parse_all(artifact.wasm())
        .filter_map(|p| match p.unwrap() {
            Payload::ModuleSection {
                unchecked_range, ..
            } => Some(&artifact.wasm()[unchecked_range]),
            _ => None,
        })
        .collect();
    assert_eq!(modules.len(), 2);
    for case in 0..6 {
        let engine = Engine::default();
        let memory_module = Module::new(&engine, modules[0]).unwrap();
        let program = Module::new(&engine, modules[1]).unwrap();
        let writes = match case {
            0 => vec![14 << 4],         // fully Ready
            1 => vec![3 << 4, 11 << 4], // partial Ready
            2 => vec![-1, 11 << 4],     // stream Pending, then future Pending
            3 => vec![-1],              // cancel pending stream, settle future
            4 => vec![14 << 4],         // cancel pending future
            _ => vec![(3 << 4) | 1],    // partial plus terminal copy error
        };
        let mut store = Store::new(
            &engine,
            State {
                writes: writes.into(),
                future_pending: (2..=4).contains(&case),
                ..Default::default()
            },
        );
        let mut linker = Linker::<State>::new(&engine);
        let memory = linker
            .instantiate_and_start(&mut store, &memory_module)
            .unwrap()
            .get_export(&store, "memory")
            .unwrap()
            .into_memory()
            .unwrap();
        store.data_mut().memory = Some(memory);
        linker.define("", "memory", memory).unwrap();
        linker
            .func_wrap("", "open-stream", |mut c: Caller<'_, State>| -> i64 {
                assert_eq!(c.data().bp, 1);
                assert!(!c.data().write_live);
                c.data_mut().write_live = true;
                c.data_mut().calls.push("new");
                (11i64 << 32) | 10
            })
            .unwrap();
        linker
            .func_wrap(
                "",
                "start-write",
                |mut c: Caller<'_, State>, handle: i32| -> i32 {
                    assert_eq!(handle, 10);
                    assert!(!c.data().future_live);
                    c.data_mut().future_live = true;
                    c.data_mut().calls.push("start");
                    12
                },
            )
            .unwrap();
        linker
            .func_wrap(
                "",
                "stream-write",
                |mut c: Caller<'_, State>, h: i32, p: i32, n: i32| -> i32 {
                    assert_eq!(h, 11);
                    assert!(c.data().write_live && c.data().pending_write.is_none());
                    assert_eq!(p as usize, c.data().bytes.len());
                    assert!(n > 0 && p + n <= 14);
                    let copy = c
                        .data_mut()
                        .writes
                        .pop_front()
                        .expect("unexpected repeated write");
                    c.data_mut().calls.push("write");
                    if copy == -1 {
                        c.data_mut().pending_write = Some((p as usize, n as usize));
                    } else {
                        let count = (copy as u32 >> 4) as usize;
                        assert!(count <= n as usize);
                        transferred(&mut c, p as usize, count);
                    }
                    copy
                },
            )
            .unwrap();
        linker
            .func_wrap(
                "",
                "stream-cancel",
                |mut c: Caller<'_, State>, h: i32| -> i32 {
                    assert_eq!(h, 11);
                    assert!(c.data_mut().pending_write.take().is_some());
                    c.data_mut().calls.push("cancel-stream");
                    0
                },
            )
            .unwrap();
        linker
            .func_wrap("", "stream-drop", |mut c: Caller<'_, State>, h: i32| {
                assert_eq!(h, 11);
                assert!(c.data().write_live && c.data().pending_write.is_none());
                c.data_mut().write_live = false;
                c.data_mut().calls.push("drop-stream");
            })
            .unwrap();
        linker
            .func_wrap(
                "",
                "future-read",
                |mut c: Caller<'_, State>, h: i32, p: i32| -> i32 {
                    assert_eq!(h, 12);
                    assert_eq!(p, 16);
                    assert!(c.data().future_live && !c.data().write_live);
                    c.data_mut().calls.push("read");
                    if c.data().future_pending {
                        c.data_mut().future_lease = true;
                        -1
                    } else {
                        0
                    }
                },
            )
            .unwrap();
        linker
            .func_wrap("", "future-drop", |mut c: Caller<'_, State>, h: i32| {
                assert_eq!(h, 12);
                assert!(c.data().future_live && !c.data().future_lease);
                c.data_mut().future_live = false;
                c.data_mut().calls.push("drop-future");
            })
            .unwrap();
        linker
            .func_wrap("", "waitable-new", |mut c: Caller<'_, State>| -> i32 {
                assert!(!c.data().active_set);
                c.data_mut().active_set = true;
                c.data_mut().sets += 1;
                20
            })
            .unwrap();
        linker
            .func_wrap("", "waitable-drop", |mut c: Caller<'_, State>, h: i32| {
                assert_eq!(h, 20);
                assert!(c.data().active_set && c.data().joined.is_none());
                c.data_mut().active_set = false;
                c.data_mut().dropped_sets += 1;
            })
            .unwrap();
        linker
            .func_wrap("", "join", |mut c: Caller<'_, State>, h: i32, set: i32| {
                assert!(c.data().active_set);
                if set == 0 {
                    assert_eq!(c.data_mut().joined.take(), Some(h));
                } else {
                    assert_eq!(set, 20);
                    assert!(c.data().joined.is_none());
                    c.data_mut().joined = Some(h);
                }
            })
            .unwrap();
        linker
            .func_wrap("", "task-return", |mut c: Caller<'_, State>, r: i32| {
                assert!(
                    c.data().outcome.is_none()
                        && !c.data().future_live
                        && !c.data().write_live
                        && !c.data().active_set
                );
                c.data_mut().outcome = Some(r);
                c.data_mut().calls.push("return");
            })
            .unwrap();
        linker
            .func_wrap("", "task-cancel", |mut c: Caller<'_, State>| {
                assert!(
                    c.data().outcome.is_none()
                        && !c.data().future_live
                        && !c.data().write_live
                        && !c.data().active_set
                );
                c.data_mut().cancelled += 1;
                c.data_mut().calls.push("cancel-task");
            })
            .unwrap();
        linker
            .func_wrap("", "backpressure-inc", |mut c: Caller<'_, State>| {
                assert_eq!(c.data().bp, 0);
                c.data_mut().bp = 1;
            })
            .unwrap();
        linker
            .func_wrap("", "backpressure-dec", |mut c: Caller<'_, State>| {
                assert_eq!(c.data().bp, 1);
                c.data_mut().bp = 0;
            })
            .unwrap();
        let instance = linker.instantiate_and_start(&mut store, &program).unwrap();
        let run = instance.get_typed_func::<(), i32>(&store, "run").unwrap();
        let callback = instance
            .get_typed_func::<(i32, i32, i32), i32>(&store, "callback")
            .unwrap();
        let outcome = run.call(&mut store, ()).unwrap();
        if (2..=4).contains(&case) {
            assert_eq!(outcome, (20 << 4) | 2);
            assert_eq!(store.data().bp, 1);
            assert!(store.data().outcome.is_none());
            if case == 2 {
                let (p, n) = store.data_mut().pending_write.take().unwrap();
                assert!(n >= 3);
                let mut bytes = vec![0; 3];
                memory.read(&store, p, &mut bytes).unwrap();
                store.data_mut().bytes.extend(bytes);
                assert_eq!(
                    callback.call(&mut store, (3, 11, 3 << 4)).unwrap(),
                    (20 << 4) | 2
                );
            } else {
                assert_eq!(callback.call(&mut store, (6, 0, 0)).unwrap(), (20 << 4) | 2);
                assert_eq!(store.data().cancelled, 0); // no completion before settlement
            }
            assert!(store.data().future_lease);
            assert_eq!(store.data().joined, Some(12));
            store.data_mut().future_lease = false;
            assert_eq!(callback.call(&mut store, (4, 12, 0)).unwrap(), 0);
        } else {
            assert_eq!(outcome, 0);
        }
        let state = store.data();
        assert_eq!(state.bp, 0);
        assert!(
            !state.write_live
                && !state.future_live
                && !state.active_set
                && state.pending_write.is_none()
                && !state.future_lease
        );
        assert!(state.writes.is_empty());
        assert_eq!(state.sets, usize::from((2..=4).contains(&case)));
        assert_eq!(state.dropped_sets, state.sets);
        assert_eq!(state.cancelled, usize::from(case == 3 || case == 4));
        assert_eq!(
            state.outcome,
            if case == 3 || case == 4 {
                None
            } else {
                Some(i32::from(case == 5))
            }
        );
        let expected: &[u8] = match case {
            3 => b"",
            5 => b"Hel",
            _ => b"Hello, world!\n",
        };
        assert_eq!(state.bytes, expected);
        assert_eq!(
            state.calls.iter().filter(|&&c| c == "drop-stream").count(),
            1
        );
        assert_eq!(
            state.calls.iter().filter(|&&c| c == "drop-future").count(),
            1
        );
    }
}

#[test]
fn actual_p3_file_core_ready_and_pending_open_sync_settle_descriptors() {
    use wasmi::{Caller, Engine, Linker, Memory, Module, Store};
    const FILE: &str = r#"use core::result::IoResult; use std::fs::create; use std::io::write_all;
async fn main()->IoResult{let out=create("x.txt")?;return await write_all(out,"abc");}"#;
    #[derive(Default)]
    struct State {
        memory: Option<Memory>,
        case: u32,
        dir: bool,
        fd: bool,
        stream: bool,
        future: bool,
        subtask: Option<i32>,
        set: bool,
        joined: Option<i32>,
        bp: bool,
        sets: usize,
        set_drops: usize,
        task_cancelled: bool,
        result: Option<i32>,
        bytes: Vec<u8>,
        events: Vec<&'static str>,
    }
    fn store32(c: &mut Caller<'_, State>, p: usize, v: i32) {
        c.data()
            .memory
            .unwrap()
            .write(c, p, &v.to_le_bytes())
            .unwrap();
    }
    let artifact = compile_wasi_p3(FILE).unwrap();
    let modules: Vec<_> = Parser::new(0)
        .parse_all(artifact.wasm())
        .filter_map(|p| match p.unwrap() {
            Payload::ModuleSection {
                unchecked_range, ..
            } => Some(&artifact.wasm()[unchecked_range]),
            _ => None,
        })
        .collect();
    for case in 0..4 {
        // 0 all ready; 1 open+sync pending; 2 cancel open; 3 cancel sync.
        let engine = Engine::default();
        let mut store = Store::new(
            &engine,
            State {
                case,
                ..Default::default()
            },
        );
        let memory_module = Module::new(&engine, modules[0]).unwrap();
        let program = Module::new(&engine, modules[1]).unwrap();
        let mut linker = Linker::<State>::new(&engine);
        let memory = linker
            .instantiate_and_start(&mut store, &memory_module)
            .unwrap()
            .get_export(&store, "memory")
            .unwrap()
            .into_memory()
            .unwrap();
        store.data_mut().memory = Some(memory);
        linker.define("", "memory", memory).unwrap();
        linker
            .func_wrap("", "dirs", |mut c: Caller<'_, State>, p: i32| {
                assert_eq!(p, 160);
                assert!(!c.data().dir);
                c.data_mut().dir = true;
                store32(&mut c, p as usize, 256);
                store32(&mut c, p as usize + 4, 1);
                store32(&mut c, 256, 30);
            })
            .unwrap();
        linker
            .func_wrap(
                "",
                "file-open",
                |mut c: Caller<'_, State>, args: i32, result: i32| -> i32 {
                    assert_eq!((args, result), (192, 176));
                    assert!(c.data().dir && !c.data().fd);
                    let mut buf = [0; 4];
                    c.data()
                        .memory
                        .unwrap()
                        .read(&c, args as usize, &mut buf)
                        .unwrap();
                    assert_eq!(i32::from_le_bytes(buf), 30);
                    c.data_mut().events.push("open");
                    if matches!(c.data().case, 1 | 2) {
                        c.data_mut().subtask = Some(32);
                        return (32 << 4) | 1;
                    }
                    c.data_mut().fd = true;
                    store32(&mut c, 176, 0);
                    store32(&mut c, 180, 31);
                    2
                },
            )
            .unwrap();
        linker
            .func_wrap(
                "",
                "file-sync",
                |mut c: Caller<'_, State>, fd: i32, p: i32| -> i32 {
                    assert_eq!((fd, p), (31, 176));
                    assert!(c.data().fd && !c.data().stream && !c.data().future);
                    c.data_mut().events.push("sync");
                    if c.data().case == 0 {
                        store32(&mut c, 176, 0);
                        2
                    } else {
                        c.data_mut().subtask = Some(33);
                        (33 << 4) | 1
                    }
                },
            )
            .unwrap();
        linker
            .func_wrap("", "desc-drop", |mut c: Caller<'_, State>, h: i32| {
                if h == 30 {
                    assert!(c.data().dir);
                    c.data_mut().dir = false;
                    c.data_mut().events.push("drop-dir");
                } else {
                    assert_eq!(h, 31);
                    assert!(c.data().fd);
                    c.data_mut().fd = false;
                    c.data_mut().events.push("drop-fd");
                }
            })
            .unwrap();
        linker
            .func_wrap("", "subtask-drop", |mut c: Caller<'_, State>, h: i32| {
                assert_eq!(c.data_mut().subtask.take(), Some(h));
                c.data_mut().events.push("drop-subtask");
            })
            .unwrap();
        linker
            .func_wrap("", "open-stream", |mut c: Caller<'_, State>| -> i64 {
                assert!(c.data().fd && !c.data().dir && !c.data().stream);
                c.data_mut().stream = true;
                (11i64 << 32) | 10
            })
            .unwrap();
        linker
            .func_wrap(
                "",
                "start-write",
                |mut c: Caller<'_, State>, fd: i32, h: i32, offset: i64| -> i32 {
                    assert_eq!((fd, h, offset), (31, 10, 0));
                    assert!(c.data().fd && c.data().stream && !c.data().future);
                    c.data_mut().future = true;
                    12
                },
            )
            .unwrap();
        linker
            .func_wrap(
                "",
                "stream-write",
                |mut c: Caller<'_, State>, h: i32, p: i32, n: i32| -> i32 {
                    assert_eq!((h, p, n), (11, 0, 3));
                    let mut buf = [0; 3];
                    c.data()
                        .memory
                        .unwrap()
                        .read(&c, p as usize, &mut buf)
                        .unwrap();
                    c.data_mut().bytes.extend(buf);
                    3 << 4
                },
            )
            .unwrap();
        linker
            .func_wrap("", "stream-cancel", |_: Caller<'_, State>, _: i32| -> i32 {
                panic!("unexpected stream cancel")
            })
            .unwrap();
        linker
            .func_wrap("", "stream-drop", |mut c: Caller<'_, State>, h: i32| {
                assert_eq!(h, 11);
                assert!(c.data().stream);
                c.data_mut().stream = false;
            })
            .unwrap();
        linker
            .func_wrap(
                "",
                "future-read",
                |c: Caller<'_, State>, h: i32, p: i32| -> i32 {
                    assert_eq!((h, p), (12, 16));
                    assert!(c.data().future && !c.data().stream);
                    0
                },
            )
            .unwrap();
        linker
            .func_wrap("", "future-drop", |mut c: Caller<'_, State>, h: i32| {
                assert_eq!(h, 12);
                assert!(c.data().future);
                c.data_mut().future = false;
            })
            .unwrap();
        linker
            .func_wrap("", "waitable-new", |mut c: Caller<'_, State>| -> i32 {
                assert!(!c.data().set);
                c.data_mut().set = true;
                c.data_mut().sets += 1;
                20
            })
            .unwrap();
        linker
            .func_wrap("", "waitable-drop", |mut c: Caller<'_, State>, h: i32| {
                assert_eq!(h, 20);
                assert!(c.data().set && c.data().joined.is_none());
                c.data_mut().set = false;
                c.data_mut().set_drops += 1;
            })
            .unwrap();
        linker
            .func_wrap("", "join", |mut c: Caller<'_, State>, h: i32, set: i32| {
                assert!(c.data().set);
                if set == 0 {
                    assert_eq!(c.data_mut().joined.take(), Some(h));
                } else {
                    assert_eq!(set, 20);
                    assert!(c.data().joined.is_none());
                    c.data_mut().joined = Some(h);
                }
            })
            .unwrap();
        linker
            .func_wrap("", "task-return", |mut c: Caller<'_, State>, r: i32| {
                assert!(
                    !c.data().dir
                        && !c.data().fd
                        && !c.data().stream
                        && !c.data().future
                        && !c.data().set
                );
                c.data_mut().result = Some(r);
            })
            .unwrap();
        linker
            .func_wrap("", "task-cancel", |mut c: Caller<'_, State>| {
                assert!(
                    !c.data().dir
                        && !c.data().fd
                        && !c.data().stream
                        && !c.data().future
                        && !c.data().set
                );
                assert!(!c.data().task_cancelled);
                c.data_mut().task_cancelled = true;
            })
            .unwrap();
        linker
            .func_wrap("", "backpressure-inc", |mut c: Caller<'_, State>| {
                assert!(!c.data().bp);
                c.data_mut().bp = true;
            })
            .unwrap();
        linker
            .func_wrap("", "backpressure-dec", |mut c: Caller<'_, State>| {
                assert!(c.data().bp);
                c.data_mut().bp = false;
            })
            .unwrap();
        let instance = linker.instantiate_and_start(&mut store, &program).unwrap();
        let run = instance.get_typed_func::<(), i32>(&store, "run").unwrap();
        let cb = instance
            .get_typed_func::<(i32, i32, i32), i32>(&store, "callback")
            .unwrap();
        let status = run.call(&mut store, ()).unwrap();
        if case == 0 {
            assert_eq!(status, 0);
        } else {
            assert_eq!(status, (20 << 4) | 2);
            if case == 1 || case == 2 {
                assert_eq!(store.data().joined, Some(32));
                // Started but incomplete subtask does not release descriptors.
                assert_eq!(cb.call(&mut store, (1, 32, 1)).unwrap(), (20 << 4) | 2);
                if case == 2 {
                    assert_eq!(cb.call(&mut store, (6, 0, 0)).unwrap(), (20 << 4) | 2);
                }
                assert!(store.data().dir && !store.data().fd && store.data().bp);
                store.data_mut().fd = true;
                memory.write(&mut store, 176, &0i32.to_le_bytes()).unwrap();
                memory.write(&mut store, 180, &31i32.to_le_bytes()).unwrap();
                let s = cb.call(&mut store, (1, 32, 2)).unwrap();
                if case == 2 {
                    assert_eq!(s, 0);
                } else {
                    assert_eq!(s, (20 << 4) | 2);
                }
            }
            if case != 2 {
                assert_eq!(store.data().joined, Some(33));
                if case == 3 {
                    assert_eq!(cb.call(&mut store, (6, 0, 0)).unwrap(), (20 << 4) | 2);
                }
                assert!(store.data().fd && store.data().bp);
                memory.write(&mut store, 176, &0i32.to_le_bytes()).unwrap();
                assert_eq!(cb.call(&mut store, (1, 33, 2)).unwrap(), 0);
            }
        }
        let s = store.data();
        assert!(
            !s.dir
                && !s.fd
                && !s.stream
                && !s.future
                && !s.bp
                && !s.set
                && s.subtask.is_none()
                && s.joined.is_none()
        );
        assert_eq!(s.sets, s.set_drops);
        assert_eq!(
            s.sets,
            match case {
                0 => 0,
                1 => 2,
                _ => 1,
            }
        );
        assert_eq!(s.task_cancelled, case >= 2);
        assert_eq!(s.result, if case >= 2 { None } else { Some(0) });
        assert_eq!(
            s.bytes,
            if case == 2 {
                b"".as_slice()
            } else {
                b"abc".as_slice()
            }
        );
        assert_eq!(s.events.iter().filter(|&&e| e == "drop-dir").count(), 1);
        assert_eq!(s.events.iter().filter(|&&e| e == "drop-fd").count(), 1);
    }
}

use natk_core::{compile_wasi_p1, verify_wasi_p1};
use wasmparser::{Encoding, Parser, Payload};
const SOURCE: &str = include_str!("../../examples/codes/hello-world.nk");
#[test]
fn source_driven_standard_preview1_module() {
    let art = compile_wasi_p1(SOURCE).unwrap();
    verify_wasi_p1(art.wasm()).unwrap();
    let changed = compile_wasi_p1(&SOURCE.replace("Hello, world!", "竹")).unwrap();
    assert_ne!(art.wasm(), changed.wasm());
    assert!(matches!(
        Parser::new(0)
            .parse_all(art.wasm())
            .next()
            .unwrap()
            .unwrap(),
        Payload::Version {
            encoding: Encoding::Module,
            ..
        }
    ));
}
#[test]
fn invalid_preview1_source_is_rejected() {
    for src in [
        "fn main()->u64{return 42;}".to_owned(),
        SOURCE.replace("await ", ""),
        SOURCE.replace("Hello, world!", "12345678901234567"),
    ] {
        assert!(compile_wasi_p1(&src).is_err(), "{src}");
    }
}

#[test]
fn actual_guest_partial_write_again_zero_and_errno_paths() {
    use wasmi::{Caller, Config, Engine, Error, Linker, Module, Store};
    #[derive(Default)]
    struct State {
        script: Vec<i32>,
        bytes: Vec<u8>,
        polls: usize,
        exit: Option<i32>,
    }
    fn memory(ctx: &mut Caller<'_, State>) -> wasmi::Memory {
        ctx.get_export("memory").unwrap().into_memory().unwrap()
    }
    fn read32(ctx: &Caller<'_, State>, memory: wasmi::Memory, addr: usize) -> u32 {
        let mut x = [0; 4];
        memory.read(ctx, addr, &mut x).unwrap();
        u32::from_le_bytes(x)
    }
    let artifact = compile_wasi_p1(SOURCE).unwrap();
    for (script, expected, exit, polls) in [
        (vec![3, 2, 9], b"Hello, world!\n".as_slice(), None, 0),
        (vec![3, -6, 2, 9], b"Hello, world!\n".as_slice(), None, 1),
        (vec![3, 0], b"Hel".as_slice(), Some(1), 0),
        (vec![3, -29], b"Hel".as_slice(), Some(1), 0),
        (vec![-6, -6], b"".as_slice(), Some(1), 1),
    ] {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, artifact.wasm()).unwrap();
        let mut store = Store::new(
            &engine,
            State {
                script,
                ..State::default()
            },
        );
        store.set_fuel(100_000).unwrap();
        let mut linker = Linker::new(&engine);
        linker
            .func_wrap(
                "wasi_snapshot_preview1",
                "fd_write",
                |mut ctx: Caller<'_, State>, fd: i32, iov: i32, count: i32, result: i32| -> i32 {
                    assert_eq!((fd, count), (1, 1));
                    let mem = memory(&mut ctx);
                    let ptr = read32(&ctx, mem, iov as usize) as usize;
                    let len = read32(&ctx, mem, iov as usize + 4) as usize;
                    let n = ctx.data_mut().script.remove(0);
                    if n < 0 {
                        return -n;
                    }
                    assert!(n as usize <= len);
                    let mut buf = vec![0; n as usize];
                    mem.read(&ctx, ptr, &mut buf).unwrap();
                    ctx.data_mut().bytes.extend_from_slice(&buf);
                    mem.write(&mut ctx, result as usize, &(n as u32).to_le_bytes())
                        .unwrap();
                    0
                },
            )
            .unwrap();
        linker
            .func_wrap(
                "wasi_snapshot_preview1",
                "poll_oneoff",
                |mut ctx: Caller<'_, State>,
                 sub: i32,
                 event: i32,
                 count: i32,
                 result: i32|
                 -> i32 {
                    assert_eq!(count, 1);
                    let mem = memory(&mut ctx);
                    assert_eq!(read32(&ctx, mem, sub as usize), 1);
                    assert_eq!(read32(&ctx, mem, sub as usize + 16), 1);
                    let mut packet = [0; 32];
                    packet[0] = 1;
                    packet[10] = 2;
                    mem.write(&mut ctx, event as usize, &packet).unwrap();
                    mem.write(&mut ctx, result as usize, &1u32.to_le_bytes())
                        .unwrap();
                    ctx.data_mut().polls += 1;
                    0
                },
            )
            .unwrap();
        linker
            .func_wrap(
                "wasi_snapshot_preview1",
                "proc_exit",
                |mut ctx: Caller<'_, State>, code: i32| -> Result<(), Error> {
                    ctx.data_mut().exit = Some(code);
                    Err(Error::i32_exit(code))
                },
            )
            .unwrap();
        let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
        let run = instance.get_typed_func::<(), ()>(&store, "_start").unwrap();
        let result = run.call(&mut store, ());
        assert_eq!(result.is_err(), exit.is_some());
        assert_eq!(store.data().bytes, expected);
        assert_eq!(store.data().exit, exit);
        assert_eq!(store.data().polls, polls);
    }
}

#[test]
#[ignore = "requires installed Wasmtime preview1 CLI"]
fn real_p1_default_run_output_and_failure() {
    use std::{
        fs,
        process::{Command, Stdio},
    };
    let path = std::env::temp_dir().join(format!(
        "natk-p1-{}-{}.wasm",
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
        fs::write(&path, compile_wasi_p1(&src).unwrap().wasm()).unwrap();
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
        fs::write(&path, compile_wasi_p1(SOURCE).unwrap().wasm()).unwrap();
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

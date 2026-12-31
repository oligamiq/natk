use natk_core::{
    BuildProfile::{Debug, Release},
    Value, compile, compile_with_profile, execute_with_output, load_bootstrap_artifact,
    verify_artifact,
};
use std::{
    io,
    io::Write,
    sync::{Arc, Mutex, atomic::AtomicBool},
};
use wasmparser::{Operator, Parser, Payload};

const CUSTOM: &str = r#"
resource Cap;
#[noncopy] #[try(Good,Bad)] enum Open{Bad(u64),Good(Cap)}
#[try(Good,Bad)] enum Result{Bad(u64),Good}
#[host(stdout_open)] extern fn get()->Open;
fn portion(offset:u64,total:u64)->u64{
 let b:bool=false&&true;let unused:u64=1+1;
 if offset>=5{return 0;}if offset>=4{return 1;}return 1+1;
}
#[host(stdout_transfer,portion)] extern async fn transfer(out:Cap,text:str16)->Result;
async fn main()->Result{let cap=get()?;return await transfer(cap,"abcde");}
"#;
#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);
impl Write for Sink {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let n = data.len().min(1);
        self.0.lock().unwrap().extend_from_slice(&data[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn bodies(bytes: &[u8]) -> Vec<Vec<u8>> {
    wasmparser::Validator::new().validate_all(bytes).unwrap();
    let mut bodies = vec![];
    for p in Parser::new(0).parse_all(bytes) {
        match p.unwrap() {
            Payload::CodeSectionEntry(b) => bodies.push(b.as_bytes().to_vec()),
            Payload::MemorySection(_)
            | Payload::TableSection(_)
            | Payload::GlobalSection(_)
            | Payload::DataSection(_)
            | Payload::ElementSection(_) => panic!("hidden guest state"),
            _ => {}
        }
    }
    bodies
}
fn policy_signals(bytes: &[u8]) -> (usize, usize) {
    let body = Parser::new(0)
        .parse_all(bytes)
        .filter_map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(b) => Some(b),
            _ => None,
        })
        .last()
        .unwrap();
    let (mut add, mut branch) = (0, 0);
    for op in body.get_operators_reader().unwrap() {
        match op.unwrap() {
            Operator::I64Add => add += 1,
            Operator::If { .. } => branch += 1,
            Operator::Call { .. } => panic!("effectful policy"),
            _ => {}
        }
    }
    (add, branch)
}
#[test]
fn core_profiled_io_actual_policy_and_protocol() {
    let release = compile_with_profile(CUSTOM, Release).unwrap();
    let debug = compile_with_profile(CUSTOM, Debug).unwrap();
    assert_eq!(release.wasm(), compile(CUSTOM).unwrap().wasm());
    let r = bodies(release.wasm());
    let d = bodies(debug.wasm());
    assert_eq!(r.len(), 3);
    assert_eq!(d.len(), 3);
    assert_eq!(
        r[..2],
        d[..2],
        "fixed open, begin and resume protocol is profile invariant"
    );
    assert_ne!(r[2], d[2]);
    let r = policy_signals(release.wasm());
    let d = policy_signals(debug.wasm());
    assert!(d.0 > r.0 && d.1 > r.1);
    for a in [&release, &debug] {
        verify_artifact(a).unwrap();
        let loaded = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        for a in [a, &loaded] {
            let sink = Sink::default();
            let (result, report) = execute_with_output(
                a,
                200_000,
                Some(Box::new(sink.clone())),
                Arc::new(AtomicBool::new(false)),
            )
            .unwrap();
            // Custom result enum puts Good at tag1.
            assert_eq!(result, Value::Enum { tag: 1, payload: 0 });
            assert_eq!(*sink.0.lock().unwrap(), b"abcde");
            assert_eq!((report.pending, report.resumes), (1, 1));
        }
    }
}

const HELLO: &str = include_str!("../../examples/codes/hello-world.nk");
const FILE: &str = include_str!("../../examples/codes/hello-file.nk");
fn error(tag: u64, kind: u64, written: u64) -> Value {
    Value::Enum {
        tag,
        payload: (kind << 32) | written,
    }
}
struct CancelWriter {
    sink: Sink,
    cancel: Arc<AtomicBool>,
}
impl Write for CancelWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let n = self.sink.write(data)?;
        self.cancel
            .store(true, std::sync::atomic::Ordering::Release);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.sink.flush()
    }
}

#[test]
fn core_io_profiles_settle_real_policy_faults_and_cancel() {
    for profile in [Release, Debug] {
        let late_bad = CUSTOM.replace("if offset>=5{return 0;}", "if offset>=2{return 100;}");
        let overflow = CUSTOM.replace("return 1+1;", "return 18446744073709551615+1;");
        for (source, expected, written) in [
            (&late_bad, b"ab".as_slice(), 2),
            (&overflow, b"".as_slice(), 0),
        ] {
            let a = compile_with_profile(source, profile).unwrap();
            let sink = Sink::default();
            let (result, r) = execute_with_output(
                &a,
                200_000,
                Some(Box::new(sink.clone())),
                Arc::new(AtomicBool::new(false)),
            )
            .unwrap();
            assert_eq!(result, error(0, 6, written));
            assert_eq!(*sink.0.lock().unwrap(), expected);
            assert_eq!((r.pending, r.resumes), (1, 1));
        }
        let a = compile_with_profile(CUSTOM, profile).unwrap();
        let sink = Sink::default();
        let cancel = Arc::new(AtomicBool::new(false));
        let writer = CancelWriter {
            sink: sink.clone(),
            cancel: cancel.clone(),
        };
        let (result, r) = execute_with_output(&a, 200_000, Some(Box::new(writer)), cancel).unwrap();
        assert_eq!(result, error(0, 4, 1));
        assert_eq!(*sink.0.lock().unwrap(), b"a");
        assert_eq!((r.pending, r.resumes), (1, 1));
        // Unprovided stdout authority fails in the existing typed outcome.
        let (result, r) =
            execute_with_output(&a, 200_000, None, Arc::new(AtomicBool::new(false))).unwrap();
        assert_eq!(result, error(0, 1, 0));
        assert_eq!((r.pending, r.resumes), (0, 0));
    }
}

#[test]
fn core_io_profiles_ready_and_pending_final_artifact_proofs() {
    use natk_core::OptimizationStatus::{Retained, Unknown, Verified};
    let empty = HELLO.replace("Hello, world!\\n", "");
    let required=empty.replace("async fn main","#[require(no_suspend,async_suspend,async_save,async_restore,async_state_transition)] #[expect(no_alloc)] async fn main");
    for profile in [Release, Debug] {
        let a = compile_with_profile(&required, profile).unwrap();
        assert_eq!(
            a.wasm(),
            compile_with_profile(&empty, profile).unwrap().wasm()
        );
        let reports = a.optimization_report();
        assert!(
            reports
                .iter()
                .filter(|e| e.required)
                .all(|e| e.status == Verified && e.module_wide_proof && !e.byte_ranges.is_empty())
        );
        assert_eq!(reports.iter().filter(|e| e.required).count(), 5);
        assert!(
            reports
                .iter()
                .any(|e| e.property == "no_alloc" && e.status == Unknown)
        );
        assert_eq!(bodies(a.wasm()).len(), 2);
        let sink = Sink::default();
        let (result, r) = execute_with_output(
            &a,
            100_000,
            Some(Box::new(sink.clone())),
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap();
        assert_eq!(result, Value::Enum { tag: 0, payload: 0 });
        assert!(sink.0.lock().unwrap().is_empty());
        assert_eq!((r.pending, r.registrations, r.resumes), (0, 0, 0));
        let pending=HELLO.replace("async fn main","#[expect(no_suspend,no_alloc,computation)] #[require_eliminated(guest_memory,guest_memory_growth)] async fn main");
        let a = compile_with_profile(&pending, profile).unwrap();
        assert_eq!(
            a.wasm(),
            compile_with_profile(HELLO, profile).unwrap().wasm()
        );
        let r = a.optimization_report();
        assert!(r.iter().any(|e| e.property == "no_suspend"
            && e.status == Retained
            && !e.byte_ranges.is_empty()));
        assert!(
            r.iter()
                .any(|e| e.property == "no_alloc" && e.status == Unknown)
        );
        assert!(
            r.iter()
                .any(|e| e.property == "computation" && e.status == Unknown)
        );
        assert!(
            r.iter()
                .filter(|e| e.required)
                .all(|e| e.status == Verified && e.module_wide_proof)
        );
        for property in ["no_suspend", "no_alloc", "computation"] {
            let hard = HELLO.replace(
                "async fn main",
                &format!("#[require({property})] async fn main"),
            );
            assert!(compile_with_profile(&hard, profile).is_err());
        }
        for invalid in [
            HELLO.replace("await ", ""),
            FILE.replace("output.txt", "../escape"),
            HELLO.replace("let out = stdout()?;", "let out = stdout()?;let moved=out;"),
            HELLO.replace(
                "return await write_all(out, \"Hello, world!\\n\");",
                "return IoResult::Ok;",
            ),
        ] {
            assert!(
                compile_with_profile(&invalid, profile).is_err(),
                "{invalid}"
            );
        }
    }
}

#[test]
fn core_file_profiles_explicit_create_new_and_no_hidden_runtime_authority() {
    use natk_core::{execute_with_directory, execute_with_filesystem_permission};
    use std::fs;
    let dir = std::env::temp_dir().join(format!(
        "natk-core-profile-file-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    for profile in [Release, Debug] {
        let sub = dir.join(format!("{profile:?}"));
        fs::create_dir(&sub).unwrap();
        let a = compile_with_profile(FILE, profile).unwrap();
        assert_eq!(bodies(a.wasm()).len(), 3);
        assert!(natk_core::execute(&a, 100_000).is_err());
        let (result, r) =
            execute_with_filesystem_permission(&a, 100_000, None, Arc::new(AtomicBool::new(false)))
                .unwrap();
        assert_eq!(result, error(1, 1, 0));
        assert_eq!((r.pending, r.resumes), (0, 0));
        assert!(!sub.join("output.txt").exists());
        let loaded = load_bootstrap_artifact(a.wasm().to_vec()).unwrap();
        let (result, r) =
            execute_with_directory(&loaded, 100_000, &sub, Arc::new(AtomicBool::new(false)))
                .unwrap();
        assert_eq!(result, Value::Enum { tag: 0, payload: 0 });
        assert_eq!((r.pending, r.resumes), (1, 1));
        assert_eq!(
            fs::read(sub.join("output.txt")).unwrap(),
            b"Hello, world!\n"
        );
        let (result, r) =
            execute_with_directory(&loaded, 100_000, &sub, Arc::new(AtomicBool::new(false)))
                .unwrap();
        assert_eq!(result, error(1, 1, 0));
        assert_eq!((r.pending, r.resumes), (0, 0));
        assert_eq!(
            fs::read(sub.join("output.txt")).unwrap(),
            b"Hello, world!\n"
        );
        fs::remove_file(sub.join("output.txt")).unwrap();
        fs::remove_dir(sub).unwrap();
    }
    fs::remove_dir(dir).unwrap();
}

#[test]
fn unused_typed_allocator_declaration_never_admitted_by_production_targets() {
    let source = format!("use alloc::typed::open;\n{CUSTOM}");
    for profile in [Debug, Release] {
        assert!(natk_core::compile_with_profile(&source, profile).is_err());
        assert!(natk_core::compile_wasi_p1_with_profile(&source, profile).is_err());
        assert!(natk_core::compile_wasi_p2_with_profile(&source, profile).is_err());
        assert!(natk_core::compile_wasi_p3_with_profile(&source, profile).is_err());
    }
}

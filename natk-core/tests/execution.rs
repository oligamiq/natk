use natk_core::{Value, compile, execute, verify_memoryless};

#[test]
fn real_sieve_runs_in_memoryless_wasm() {
    let source = include_str!("../../examples/codes/sieve-of-eratosthenes.nk");
    let artifact = compile(source).unwrap();
    verify_memoryless(artifact.wasm()).unwrap();
    let expected = (2..64u64)
        .filter(|&n| (2..n).all(|d| n % d != 0))
        .fold(0u64, |mask, n| mask | (1 << n));
    assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(expected));
}

fn eval(src: &str) -> Value {
    execute(&compile(src).unwrap(), 100_000).unwrap()
}

#[test]
fn typed_calls_scope_assignment_and_boolean_control() {
    let src = "fn f(x: u64, enabled: bool) -> u64 { let mut a: u64 = x; if enabled { let x: u64 = 2; a = a + x; } else { a = a - 1; } a } let r = f(9, true);";
    assert_eq!(eval(src), Value::U64(11));
    assert_eq!(
        eval("let a: u64 = 1; let r: bool = false && (a / 0 == 1) || true;"),
        Value::Bool(true)
    );
}

#[test]
fn checked_unsigned_arithmetic_and_shift_contract() {
    for src in [
        "let a: u64 = 18446744073709551615 + 1;",
        "let a: u64 = 0 - 1;",
        "let a: u64 = 18446744073709551615 * 2;",
        "let a: u64 = 1 / 0;",
        "let a: u64 = 1 % 0;",
    ] {
        let artifact = compile(src).unwrap();
        assert!(execute(&artifact, 10_000).is_err(), "{src}");
    }
    assert_eq!(
        eval("let a: u64 = 18446744073709551615 * 0;"),
        Value::U64(0)
    );
    assert_eq!(eval("let a: u64 = 1 << 64;"), Value::U64(1));
    assert_eq!(eval("let a: u64 = 128 >> 65;"), Value::U64(64));
    assert_eq!(
        eval("let a: u64 = 18446744073709551615 / 3;"),
        Value::U64(u64::MAX / 3)
    );
}

#[test]
fn return_break_continue() {
    let src = "fn f(n: u64) -> u64 { let mut i: u64 = 0; let mut total: u64 = 0; while i < n { i = i + 1; if i == 2 { continue; } if i == 5 { break; } total = total + i; } if total == 8 { return total; } 0 } let r = f(20);";
    assert_eq!(eval(src), Value::U64(8));
}

#[test]
fn unsupported_or_ill_typed_programs_fail_before_emission() {
    for src in [
        "let a: u64 = true;",
        "let a: u64 = 1; a = 2;",
        "let a: u64 = 18446744073709551616;",
        "let a = 1;",
        "let a: u64 = missing;",
        "let a: u64 = 1.5;",
        "let a: u64 = 1; let b: bool = a;",
        "fn f(x: u64) -> u64 { x } let x = f(true);",
        "fn f() -> u64 { }",
        "fn f(x: &mut u64) -> u64 { 1 }",
        "fn f() -> u64 { #[require_eliminated(branch)] if true { return 1; } 0 }",
        "fn f() -> u64 { #[require(no_alloc, invented)] let x: u64 = 1; x }",
        "let x = \"text\";",
        "break;",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

#[test]
fn fuel_limits_unbounded_guest_work() {
    let module = compile("while true { }").unwrap();
    assert!(execute(&module, 100).is_err());
}

#[test]
fn final_artifact_verifier_rejects_memory_and_opaque_imports() {
    use wasm_encoder::{EntityType, ImportSection, MemorySection, MemoryType, Module, TypeSection};
    let mut memory = MemorySection::new();
    memory.memory(MemoryType {
        minimum: 1,
        maximum: None,
        memory64: false,
        shared: false,
        page_size_log2: None,
    });
    let mut module = Module::new();
    module.section(&memory);
    let bytes = module.finish();
    assert!(wasmparser::Validator::new().validate_all(&bytes).is_ok());
    assert!(verify_memoryless(&bytes).is_err());

    let mut types = TypeSection::new();
    types.ty().function([], []);
    let mut imports = ImportSection::new();
    imports.import("host", "opaque", EntityType::Function(0));
    let mut module = Module::new();
    module.section(&types).section(&imports);
    let bytes = module.finish();
    assert!(wasmparser::Validator::new().validate_all(&bytes).is_ok());
    assert!(verify_memoryless(&bytes).is_err());
}

#[test]
fn nested_arithmetic_and_explicit_return_paths() {
    assert_eq!(eval("let a: u64 = (4 + 5) * (2 + 3);"), Value::U64(45));
    assert_eq!(
        eval("fn f(b: bool) -> u64 { if b { return 1; } else { return 2; } } let r = f(false);"),
        Value::U64(2)
    );
    assert_eq!(
        eval("let a: u64 = 0 * 18446744073709551615;"),
        Value::U64(0)
    );
    assert_eq!(eval("let a: u64 = 0 - 0;"), Value::U64(0));
    assert_eq!(eval("let a: u64 = -0;"), Value::U64(0));
    assert!(execute(&compile("let a: u64 = -1;").unwrap(), 1000).is_err());
    let src = "fn f(x: u64) -> u64 { if x == 0 { return 1; } x * f(x - 1) } let r = f(5);";
    assert_eq!(eval(src), Value::U64(120));
}

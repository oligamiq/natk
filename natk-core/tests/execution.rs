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
    let src = "fn f(x: u64, enabled: bool) -> u64 { let mut a: u64 = x; if enabled { let x: u64 = 2; a = a + x; } else { a = a - 1; } a } fn main() -> u64 { return f(9, true); }";
    assert_eq!(eval(src), Value::U64(11));
    assert_eq!(
        eval("fn main() -> bool { let a: u64 = 1; return false && (a / 0 == 1) || true; }"),
        Value::Bool(true)
    );
}

#[test]
fn checked_unsigned_arithmetic_and_shift_contract() {
    for src in [
        "fn main() -> u64 { return 18446744073709551615 + 1; }",
        "fn main() -> u64 { return 0 - 1; }",
        "fn main() -> u64 { return 18446744073709551615 * 2; }",
        "fn main() -> u64 { return 1 / 0; }",
        "fn main() -> u64 { return 1 % 0; }",
    ] {
        let artifact = compile(src).unwrap();
        assert!(execute(&artifact, 10_000).is_err(), "{src}");
    }
    assert_eq!(
        eval("fn main() -> u64 { return 18446744073709551615 * 0; }"),
        Value::U64(0)
    );
    assert_eq!(eval("fn main() -> u64 { return 1 << 64; }"), Value::U64(1));
    assert_eq!(
        eval("fn main() -> u64 { return 128 >> 65; }"),
        Value::U64(64)
    );
    assert_eq!(
        eval("fn main() -> u64 { return 18446744073709551615 / 3; }"),
        Value::U64(u64::MAX / 3)
    );
}

#[test]
fn return_break_continue() {
    let src = "fn f(n: u64) -> u64 { let mut i: u64 = 0; let mut total: u64 = 0; while i < n { i = i + 1; if i == 2 { continue; } if i == 5 { break; } total = total + i; } if total == 8 { return total; } 0 } fn main() -> u64 { return f(20); }";
    assert_eq!(eval(src), Value::U64(8));
}

#[test]
fn unsupported_or_ill_typed_programs_fail_before_emission() {
    for src in [
        "fn main() -> u64 { let a: u64 = true; return a; }",
        "fn main() -> u64 { let a: u64 = 1; a = 2; return a; }",
        "fn main() -> u64 { return 18446744073709551616; }",
        "fn main() -> u64 { let a = 1; return a; }",
        "fn main() -> u64 { return missing; }",
        "fn main() -> u64 { return 1.5; }",
        "fn main() -> bool { let a: u64 = 1; let b: bool = a; return b; }",
        "fn f(x: u64) -> u64 { x } fn main() -> u64 { return f(true); }",
        "fn main() -> u64 { }",
        "fn f(x: &mut u64) -> u64 { 1 } fn main() -> u64 { return 0; }",
        "fn f(x: bool) -> bool {x} fn main() -> u64 { #[require_eliminated(branch)] if f(true) { return 1; } 0 }",
        "fn main() -> u64 { #[require(no_alloc, invented)] let x: u64 = 1; x }",
        "fn main() { let x = \"text\"; }",
        "fn main() { break; }",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

#[test]
fn fuel_limits_unbounded_guest_work() {
    let module = compile("fn main() { while true { } }").unwrap();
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
    assert_eq!(
        eval(
            "fn f() -> bool {true} fn main() -> u64 { #[require_eliminated(branch)] if f() { return 1; } 0 }"
        ),
        Value::U64(1)
    );
    assert_eq!(
        eval("fn main() -> u64 { return (4 + 5) * (2 + 3); }"),
        Value::U64(45)
    );
    assert_eq!(
        eval(
            "fn f(b: bool) -> u64 { if b { return 1; } else { return 2; } } fn main() -> u64 { return f(false); }"
        ),
        Value::U64(2)
    );
    assert_eq!(
        eval("fn main() -> u64 { return 0 * 18446744073709551615; }"),
        Value::U64(0)
    );
    assert_eq!(eval("fn main() -> u64 { return 0 - 0; }"), Value::U64(0));
    assert_eq!(eval("fn main() -> u64 { return -0; }"), Value::U64(0));
    assert!(execute(&compile("fn main() -> u64 { return -1; }").unwrap(), 1000).is_err());
    let src = "fn f(x: u64) -> u64 { if x == 0 { return 1; } x * f(x - 1) } fn main() -> u64 { return f(5); }";
    assert_eq!(eval(src), Value::U64(120));
}

#[test]
fn main_is_the_only_entry_and_returns_its_value() {
    use wasmparser::{ExternalKind, Parser, Payload};
    let source =
        "fn helper() -> u64 { 99 } fn main() -> u64 { let unused: u64 = helper(); return 17; }";
    let artifact = compile(source).unwrap();
    assert_eq!(execute(&artifact, 1000).unwrap(), Value::U64(17));
    let mut entries = Vec::new();
    for section in Parser::new(0).parse_all(artifact.wasm()) {
        if let Payload::ExportSection(exports) = section.unwrap() {
            entries.extend(exports.into_iter().map(|e| e.unwrap()));
        }
    }
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "_start");
    assert_eq!(entries[0].kind, ExternalKind::Func);
    assert_eq!(entries[0].index, 0); // folded unused helper is physically removed
    let bodies = Parser::new(0)
        .parse_all(artifact.wasm())
        .filter(|p| matches!(p, Ok(Payload::CodeSectionEntry(_))))
        .count();
    assert_eq!(bodies, 1); // directly exports the retained main, not a wrapper
    assert_eq!(eval("fn main() -> u64 { 42 }"), Value::U64(42));
    assert_eq!(
        eval("fn main() -> bool { return true; }"),
        Value::Bool(true)
    );
    assert_eq!(eval("fn main() { return; }"), Value::Unit);
}

#[test]
fn invalid_executable_entries_are_diagnosed() {
    for (source, reason) in [
        ("", "missing main"),
        ("fn sieve() -> u64 { 5 }", "missing main"),
        (
            "fn main(x: u64) -> u64 { x }",
            "main must have no parameters",
        ),
        ("fn main() {} fn main() {}", "duplicate function"),
        (
            "fn main() -> u64 { return 7; } let old: u64 = 99;",
            "top-level executable statements",
        ),
        ("let old: u64 = 99;", "top-level executable statements"),
    ] {
        let errors = compile(source).unwrap_err();
        assert!(
            errors.iter().any(|e| e.message.contains(reason)),
            "{source}: {errors:?}"
        );
    }
}

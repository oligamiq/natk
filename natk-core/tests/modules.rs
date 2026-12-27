use natk_core::{SourceModule, Value, compile_with_modules, execute};
#[test]
fn ordinary_transitive_modules_and_nominal_symbols() {
    let modules = [
        SourceModule {
            path: "math::one",
            source: "pub fn twice(x:u64)->u64{return x*2;} fn secret()->u64{return 99;}",
        },
        SourceModule {
            path: "math::two",
            source: "use math::one::twice as base; pub fn twice(x:u64)->u64{return twice_inner(x);} fn twice_inner(x:u64)->u64{return base(x);}",
        },
    ];
    // Alias import to disambiguate a normal user library from another.
    let source =
        "use math::one::twice as a; use math::two::twice as b; fn main()->u64{return a(2)+b(3);}";
    let artifact = compile_with_modules(source, &modules).unwrap();
    assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(10));
}
#[test]
fn missing_private_and_duplicate_imports_fail() {
    let modules = [SourceModule {
        path: "m",
        source: "pub fn f()->u64{return 1;} fn secret()->u64{return 0;}",
    }];
    for source in [
        "use absent::f; fn main()->u64{return f();}",
        "use m::absent; fn main()->u64{return absent();}",
        "use m::secret; fn main()->u64{return secret();}",
        "use m::f; use m::f; fn main()->u64{return f();}",
    ] {
        assert!(compile_with_modules(source, &modules).is_err(), "{source}");
    }
}

#[test]
fn no_unimported_root_capture_or_nominal_aliasing() {
    let modules = [
        SourceModule {
            path: "m",
            source: "pub fn f()->u64{return hidden();}",
        },
        SourceModule {
            path: "a",
            source: "pub enum Choice { Yes(u64) } pub fn a()->Choice{return Choice::Yes(1);}",
        },
        SourceModule {
            path: "b",
            source: "pub enum Choice { Yes(u64) } pub fn b(x:Choice)->u64{match x { Choice::Yes(v)=>{return v;},}}",
        },
    ];
    let src = "use m::f; fn hidden()->u64{return 7;} fn main()->u64{return f();}";
    assert!(compile_with_modules(src, &modules).is_err());
    let src = "use a::a; use b::b; fn main()->u64{return b(a());}";
    assert!(compile_with_modules(src, &modules).is_err());
}
#[test]
fn embedded_std_result_is_ordinary_source_module() {
    use natk_core::compile;
    let src = "use core::result::U64Result as Outcome; fn f()->Outcome{return Outcome::Ok(9);} fn main()->u64{match f(){Outcome::Ok(v)=>{return v;},Outcome::Err(e)=>{return e;},}}";
    assert_eq!(
        execute(&compile(src).unwrap(), 100_000).unwrap(),
        Value::U64(9)
    );
}

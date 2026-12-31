use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_artifact_output,
};
const MODULES: &[SourceModule<'static>] = &[
    SourceModule {
        path: "bootstrap::artifact_verify",
        source: include_str!("../../bootstrap/artifact_verify.nk"),
    },
    SourceModule {
        path: "bootstrap::bundle_codegen",
        source: include_str!("../../bootstrap/bundle_codegen.nk"),
    },
    SourceModule {
        path: "bootstrap::region_signatures",
        source: include_str!("../../bootstrap/region_signatures.nk"),
    },
    SourceModule {
        path: "bootstrap::wasi_adapter_p1",
        source: include_str!("../../bootstrap/wasi_adapter_p1.nk"),
    },
    SourceModule {
        path: "bootstrap::wasi_adapter_support",
        source: include_str!("../../bootstrap/wasi_adapter_support.nk"),
    },
    SourceModule {
        path: "bootstrap::wasi_adapter_component",
        source: include_str!("../../bootstrap/wasi_adapter_component.nk"),
    },
    SourceModule {
        path: "bootstrap::codegen_body",
        source: include_str!("../../bootstrap/codegen_body.nk"),
    },
    SourceModule {
        path: "bootstrap::codegen_expr",
        source: include_str!("../../bootstrap/codegen_expr.nk"),
    },
    SourceModule {
        path: "bootstrap::codegen_match",
        source: include_str!("../../bootstrap/codegen_match.nk"),
    },
    SourceModule {
        path: "bootstrap::emitter",
        source: include_str!("../../bootstrap/emitter.nk"),
    },
    SourceModule {
        path: "bootstrap::layout",
        source: include_str!("../../bootstrap/layout.nk"),
    },
    SourceModule {
        path: "bootstrap::lexer",
        source: include_str!("../../bootstrap/lexer.nk"),
    },
    SourceModule {
        path: "bootstrap::lexer_input",
        source: include_str!("../../bootstrap/lexer_input.nk"),
    },
    SourceModule {
        path: "bootstrap::module_parser",
        source: include_str!("../../bootstrap/module_parser.nk"),
    },
    SourceModule {
        path: "bootstrap::ownership",
        source: include_str!("../../bootstrap/ownership.nk"),
    },
    SourceModule {
        path: "bootstrap::parser",
        source: include_str!("../../bootstrap/parser.nk"),
    },
    SourceModule {
        path: "bootstrap::resolve",
        source: include_str!("../../bootstrap/resolve.nk"),
    },
    SourceModule {
        path: "bootstrap::typed_contract",
        source: include_str!("../../bootstrap/typed_contract.nk"),
    },
    SourceModule {
        path: "bootstrap::typed_flow",
        source: include_str!("../../bootstrap/typed_flow.nk"),
    },
    SourceModule {
        path: "bootstrap::semantic",
        source: include_str!("../../bootstrap/semantic.nk"),
    },
    SourceModule {
        path: "bootstrap::signatures",
        source: include_str!("../../bootstrap/signatures.nk"),
    },
    SourceModule {
        path: "bootstrap::syntax",
        source: include_str!("../../bootstrap/syntax.nk"),
    },
    SourceModule {
        path: "bootstrap::type_checker",
        source: include_str!("../../bootstrap/type_checker.nk"),
    },
    SourceModule {
        path: "bootstrap::unicode",
        source: include_str!("../../bootstrap/unicode.nk"),
    },
    SourceModule {
        path: "bootstrap::wasm_writer",
        source: include_str!("../../bootstrap/wasm_writer.nk"),
    },
];
fn compiler() -> Artifact {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    compile_with_modules(
        include_str!("../../examples/codes/bootstrap-compile-bundle.nk"),
        &registry,
    )
    .unwrap()
}
fn framed(root: &str, modules: &[(&str, &str)]) -> Vec<u8> {
    let mut out = format!("\n{}\n{}\n@\n", root.len(), root);
    for (path, source) in modules {
        out.push_str(&format!("{path}\n{}\n{source}\n@\n", source.len()));
    }
    out.into_bytes()
}
fn output(a: &Artifact, source: Vec<u8>) -> (Value, Option<Vec<u8>>) {
    let cap = source.len() * 32 + 32768;
    let (status, bytes) =
        execute_with_artifact_output(a, 2_000_000_000, Some(source), cap).unwrap();
    (status, bytes.map(|b| b.into_bytes()))
}
fn run(bytes: &[u8]) -> Result<u64, wasmi::Error> {
    wasmparser::Validator::new().validate_all(bytes).unwrap();
    let engine = wasmi::Engine::default();
    let module = wasmi::Module::new(&engine, bytes).unwrap();
    let mut store = wasmi::Store::new(&engine, ());
    let instance = wasmi::Linker::new(&engine)
        .instantiate_and_start(&mut store, &module)
        .unwrap();
    instance
        .get_typed_func::<(), i64>(&store, "_start")
        .unwrap()
        .call(&mut store, ())
        .map(|n| n as u64)
}

#[test]
fn native_finite_match_priority_types_and_owner_roundtrip() {
    let c = compiler();
    for (source, expected) in [
        (
            "fn classify(c:u64)->u64{ return match c { 0x41..=0x5a | 0x61..=0x7a | 0x5f => 1, 0x50..=0x70 => 2, _ => 3 }; } fn main()->u64{ let mut c:u64=0x50; return classify(c)*100+classify(0x60)*10+classify(0); }",
            123,
        ),
        (
            "fn f(c:u64)->u64{return match c{0..=18446744073709551614=>1,18446744073709551615=>2};}fn main()->u64{return f(18446744073709551615);}",
            2,
        ),
        (
            "fn f(c:bool)->u64{return match c{true=>42,false=>1/0};}fn main()->u64{let mut c:bool=true;return f(c);}",
            42,
        ),
        ("fn main()->u64{return match 6{_=>2,6=>9};}", 2),
        (
            "#[noncopy] enum Counter{Count(u64)} fn next(c:&mut Counter)->u64{c.payload=c.payload+1;return c.payload;}fn consume(c:Counter)->u64{match c{Counter::Count(v)=>{return v;},}}fn main()->u64{let mut c:Counter=Counter::Count(5);let result:u64=match next(&mut c){6=>40,_=>0};return result+consume(c);}",
            46,
        ),
        (
            "#[require(branch)]fn main()->u64{return match 7{7=>42,_=>1/0};}",
            42,
        ),
        (
            "#[require(branch)]fn f(c:u64)->u64{return match c{0=>42,1=>42,_=>42};}fn main()->u64{let mut c:u64=1;return f(c);}",
            42,
        ),
    ] {
        let (status, bytes) = output(&c, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        natk_core::verify_memoryless(&bytes).unwrap();
        assert_eq!(run(&bytes).unwrap(), expected, "{source}");
    }
}
#[test]
fn native_finite_match_invalid_cases_never_publish() {
    let c = compiler();
    for source in [
        "fn main()->u64{return match 5{1..=9=>2};}",
        "fn main()->u64{return match 5{9..=1=>2,_=>3};}",
        "fn main()->u64{return match true{1=>2,_=>3};}",
        "fn main()->u64{return match 5{_=>2,5=>false};}",
        "fn main()->u64{return match 5{0..=18446744073709551616=>2,_=>3};}",
    ] {
        let (status, bytes) = output(&c, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none(), "{source}");
    }
}

#[test]
fn native_labeled_match_and_state_quotient() {
    let c = compiler();
    for source in [
        "enum Xid{Start,Continue,None}fn classify(c:u64)->Xid{return 'classify: match c{0x41..=0x5a|0x61..=0x7a|0x5f=>Xid::Start,0x30..=0x39=>Xid::Continue,_=>Xid::None,};}fn main()->u64{match classify(0x41){Xid::Start=>{return 42;},Xid::Continue=>{return 2;},Xid::None=>{return 0;},}}",
        "enum State{First,Body}fn parse(state:State)->bool{return 'parse: match state{State::First=>{continue 'parse State::Body;},State::Body=>{break 'parse true;},};}fn main()->u64{if parse(State::First){return 42;}return 0;}",
        "fn next()->u64{let mut n:u64=0;n=n+1;return n;}fn parse(s:u64)->u64{return 'parse: match s{0=>{continue 'parse next();},1=>{break 'parse 42;},_=>{break 'parse 1/0;},};}fn main()->u64{return parse(0);}",
        "enum State{First,Body,Other}#[require(branch)]fn parse(state:State)->bool{return 'parse: match state{State::First=>{continue 'parse State::Body;},State::Body=>{break 'parse true;},State::Other=>{break 'parse true;},};}fn main()->u64{let mut s:State=State::First;if parse(s){return 42;}return 0;}",
    ] {
        let (status, bytes) = output(&c, framed(source, &[]));
        assert_eq!(status, Value::U64(0), "{source}");
        let bytes = bytes.unwrap();
        natk_core::verify_memoryless(&bytes).unwrap();
        assert_eq!(run(&bytes).unwrap(), 42, "{source}");
    }
    let src =
        "fn main()->u64{return 'parse: match 0{0=>{continue 'parse 0;},_=>{break 'parse 42;},};}";
    let (status, bytes) = output(&c, framed(src, &[]));
    assert_eq!(status, Value::U64(0));
    let bytes = bytes.unwrap();
    let mut config = wasmi::Config::default();
    config.consume_fuel(true);
    let engine = wasmi::Engine::new(&config);
    let module = wasmi::Module::new(&engine, &bytes[..]).unwrap();
    let mut store = wasmi::Store::new(&engine, ());
    store.set_fuel(100).unwrap();
    let instance = wasmi::Linker::new(&engine)
        .instantiate_and_start(&mut store, &module)
        .unwrap();
    assert!(
        instance
            .get_typed_func::<(), i64>(&store, "_start")
            .unwrap()
            .call(&mut store, ())
            .is_err()
    );
}

#[test]
fn native_labeled_match_rejects_wrong_scope_types_and_owner_loss() {
    let c = compiler();
    for source in [
        "fn main()->u64{return 'm: match 0{0=>{continue 'other 1;},_=>{break 'm 42;},};}",
        "fn main()->u64{return 'm: match 0{0=>{continue 'm true;},_=>{break 'm 42;},};}",
        "fn main()->u64{return 'm: match 0{0=>{break 'm false;},_=>{break 'm 42;},};}",
        "enum State{A,B}fn main()->u64{return 'm: match State::A{State::A=>{break 'm 42;},};}",
        "enum State{A,B}fn main()->u64{return 'm: match State::A{State::Missing=>{break 'm 42;},_=>{break 'm 0;},};}",
        "#[noncopy]enum Owner{A(u64)}fn main()->u64{let owner:Owner=Owner::A(1);return 'm: match 0{0=>{break 'm 42;},_=>{break 'm 0;},};}",
    ] {
        let (status, bytes) = output(&c, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none(), "{source}");
    }
}

#[path = "fixtures/unicode_oracle.rs"]
mod unicode_oracle;

#[test]
fn native_unicode_classifier_matches_independent_oracle_exhaustively() {
    let c = compiler();
    let (status, bytes) = output(
        &c,
        framed(
            include_str!("fixtures/unicode_check.nk"),
            &[
                (
                    "bootstrap::unicode",
                    include_str!("../../bootstrap/unicode.nk"),
                ),
                (
                    "std::io::input",
                    include_str!("../../library/std/io/input.nk"),
                ),
            ],
        ),
    );
    assert_eq!(status, Value::U64(0));
    let artifact = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    let result =
        natk_core::execute_with_input(&artifact, 2_000_000_000, unicode_oracle::oracle()).unwrap();
    assert_eq!(
        result,
        Value::U64(0),
        "first mismatched codepoint is result - 1"
    );
}

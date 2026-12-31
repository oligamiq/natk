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

use wasmparser::{Operator, Parser, Payload};

fn compile(c: &Artifact, source: &str) -> Vec<u8> {
    let (status, bytes) = output(c, framed(source, &[]));
    assert_eq!(status, Value::U64(0), "{source}");
    let bytes = bytes.unwrap();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    bytes
}
fn count_conditional(bytes: &[u8]) -> usize {
    Parser::new(0)
        .parse_all(bytes)
        .map(|p| match p.unwrap() {
            Payload::CodeSectionEntry(b) => b
                .get_operators_reader()
                .unwrap()
                .into_iter()
                .filter(|op| {
                    matches!(
                        op.as_ref().unwrap(),
                        Operator::If { .. } | Operator::BrIf { .. } | Operator::BrTable { .. }
                    )
                })
                .count(),
            _ => 0,
        })
        .sum()
}
#[test]
fn closed_true_false_and_implicit_else_are_pruned_in_actual_wasm() {
    let c = compiler();
    for (source, expected) in [
        (
            "#[require(branch)]fn main()->u64{let mut n:u64=1;if (true&&true)==true{n=42;}else{n=7;}return n;}",
            42,
        ),
        (
            "#[require(branch)]fn main()->u64{let mut n:u64=1;if false{n=7;}else{n=42;}return n;}",
            42,
        ),
        (
            "#[require(branch)]fn main()->u64{let mut n:u64=42;if false{n=7;}return n;}",
            42,
        ),
        (
            "#[require(branch)]fn main()->u64{if true{return 42;}else{return 7;}}",
            42,
        ),
    ] {
        let bytes = compile(&c, source);
        assert_eq!(run(&bytes).unwrap(), expected);
        assert_eq!(count_conditional(&bytes), 0, "{source}");
    }
}
#[test]
fn closed_if_retains_only_selected_traps_but_checks_dead_source() {
    let c = compiler();
    for source in [
        "#[require(branch)]fn main()->u64{if true{return 42;}else{return 1/0;}}",
        "#[require(branch)]fn main()->u64{if false{return 18446744073709551615+1;}else{return 42;}}",
    ] {
        let bytes = compile(&c, source);
        assert_eq!(run(&bytes).unwrap(), 42);
        assert_eq!(count_conditional(&bytes), 0);
    }
    for source in [
        "fn main()->u64{if true{return 1/0;}else{return 42;}}",
        "fn main()->u64{if false{return 42;}else{return 18446744073709551615+1;}}",
    ] {
        let bytes = compile(&c, source);
        assert!(run(&bytes).is_err(), "selected checked trap lost: {source}");
    }
    for source in [
        "fn main()->u64{if false{return missing;}return 42;}",
        "fn main()->u64{if true{return 42;}else{return true+false;}}",
        "fn main()->u64{if false{let n:bool=42;}return 42;}",
        // A numeric comparison without any typed operand is not resolved by
        // the optimizer: ordinary type checking must succeed before folding.
        "fn main()->u64{if (2*3)==6{return 42;}else{return 7;}}",
    ] {
        let (status, bytes) = output(&c, framed(source, &[]));
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none());
    }
}
#[test]
fn chosen_outer_owner_state_and_nested_scope_are_preserved() {
    let c = compiler();
    for (source, expected) in [
        (
            "#[noncopy] enum E {Owned(u64)}fn take(e:E)->u64{match e{E::Owned(n)=>{return n;},}}fn main()->u64{let e:E=E::Owned(42);let mut n:u64=0;if true{n=take(e);}return n;}",
            42,
        ),
        (
            "#[noncopy] enum E {Owned(u64)}fn take(e:E)->u64{match e{E::Owned(n)=>{return n;},}}fn main()->u64{let e:E=E::Owned(42);let mut n:u64=0;if false{n=take(e);}return take(e);}",
            42,
        ),
        (
            "fn main()->u64{let n:u64=42;if true{let n:u64=7;n;}return n;}",
            42,
        ),
    ] {
        let bytes = compile(&c, source);
        assert_eq!(run(&bytes).unwrap(), expected);
    }
    let invalid =
        "fn main()->u64{if false{let e:E=E::Owned(1);}return 42;}#[noncopy]enum E{Owned(u64)}";
    let (status, bytes) = output(&c, framed(invalid, &[]));
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}
#[test]
fn selected_break_continue_keep_actual_targets_and_dynamic_branch_remains() {
    let c = compiler();
    let source = "fn main()->u64{let mut i:u64=1;while i<8{i=i<<1;if true{continue;}else{break;}i=99;}return i;}";
    let bytes = compile(&c, source);
    assert_eq!(run(&bytes).unwrap(), 8);
    assert_eq!(count_conditional(&bytes), 1);
    let source = "fn main()->u64{let mut i:u64=1;while i<8{i=i<<1;if false{continue;}else{break;}i=99;}return i;}";
    let bytes = compile(&c, source);
    assert_eq!(run(&bytes).unwrap(), 2);
    assert_eq!(count_conditional(&bytes), 1);
    let source = "fn f(b:bool)->u64{if b{return 42;}else{return 7;}}fn main()->u64{f(true)}";
    let bytes = compile(&c, source);
    assert_eq!(run(&bytes).unwrap(), 42);
    assert!(count_conditional(&bytes) > 0);
    let attr = "#[require(branch)]fn f(b:bool)->u64{if b{return 42;}else{return 7;}}fn main()->u64{f(true)}";
    let (status, bytes) = output(&c, framed(attr, &[]));
    let Value::U64(code) = status else {
        panic!("invalid status")
    };
    assert_eq!(code & 1023, 106);
    assert!(bytes.is_none());
}
#[test]
fn closed_condition_probe() {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let source = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use bootstrap::parser::parse_whole;
use bootstrap::parser::Parse;
use bootstrap::semantic::closed_scalar;
use bootstrap::semantic::ScalarConstant;
use std::io::input::length;
use std::io::input::byte;
use bootstrap::syntax::statement;
use bootstrap::syntax::Parsed;
use bootstrap::type_checker::grouped_expression;
fn run(s:&Input)->u64{
    if byte(&s,0)==105{
        let len:u64=length(&s);match statement(&s,0,len,false){
            Parsed::Ok(stmt)=>{match grouped_expression(&s,stmt.name_start,stmt.name_end){Parse::Ok(c)=>{let v:ScalarConstant=closed_scalar(&s,c);return v.ty*10+v.value;},Parse::Err(e)=>{return 102;},}},Parsed::Err(e)=>{return 103;},
        }
    }
    match parse_whole(&s){
        Parse::Ok(n)=>{let v:ScalarConstant=closed_scalar(&s,n);return v.ty*10+v.value;},
        Parse::Err(e)=>{return 100;},
    }
}
fn main()->u64{match acquire(){Open::Ok(s)=>{let r:u64=run(&s);release(s);return r;},Open::Err(e)=>{return 101;},}}
"#;
    let a = compile_with_modules(source, &registry).unwrap();
    for (s, expected) in [
        ("2*3", 16),
        ("(2*3)", 16),
        ("2*3==6", 21),
        ("(2*3)==6", 21),
        ("true&&true", 21),
        ("true", 21),
        ("if (2*3)==6{n=42;}else{n=7;}", 21),
        ("if (2*3)==6{n=42;}else{n=7;}return n;", 21),
    ] {
        let got =
            natk_core::execute_with_input_and_storage(&a, 100_000_000, s.as_bytes().to_vec(), 1024)
                .unwrap();
        eprintln!("{s}: {got:?}; expected {expected}");
        assert_eq!(got, Value::U64(expected), "{s}");
    }
}

fn native_profile_request(c: &Artifact, marker: &str, source: &str) -> (Value, Option<Vec<u8>>) {
    let mut input = marker.as_bytes().to_vec();
    input.extend(framed(source, &[]));
    output(c, input)
}
#[test]
fn native_debug_real_output_profile_retains_checked_operations_and_functions() {
    let c = compiler();
    let source = "fn dead()->u64{return 17;}fn answer()->u64{return 20+22;}fn main()->u64{if true{return answer();}else{return 1/0;}}";
    let release = compile(&c, source);
    let (s, b) = native_profile_request(&c, "@core-debug", source);
    assert_eq!(s, Value::U64(0), "native debug profile must be accepted");
    let debug = b.unwrap();
    let (s, b) = native_profile_request(&c, "@core-release", source);
    assert_eq!(s, Value::U64(0));
    assert_eq!(b.unwrap(), release);
    let shape = |bytes: &[u8]| {
        let mut counts = (0, 0, 0, 0);
        for p in Parser::new(0).parse_all(bytes) {
            if let Payload::CodeSectionEntry(body) = p.unwrap() {
                counts.0 += 1;
                for op in body.get_operators_reader().unwrap() {
                    match op.unwrap() {
                        Operator::Call { .. } => counts.1 += 1,
                        Operator::If { .. } => counts.2 += 1,
                        Operator::I64Add => counts.3 += 1,
                        _ => {}
                    }
                }
            }
        }
        counts
    };
    assert_eq!(shape(&release), (1, 0, 0, 0));
    let d = shape(&debug);
    assert_eq!(d.0, 3);
    assert!(d.1 > 0 && d.2 > 0 && d.3 > 0, "{d:?}");
    for b in [&release, &debug] {
        assert_eq!(run(b).unwrap(), 42);
    }
}

#[test]
fn native_debug_proof_uses_actual_final_identity_and_scope() {
    let c = compiler();
    for source in [
        "#[require(computation)]fn main()->u64{return 20+22;}",
        "fn main()->u64{#[require(branch)]if true{return 42;}else{return 1/0;}}",
        "fn dead()->u64{#[require(computation)]return 20+22;}fn main()->u64{return 42;}",
    ] {
        let release = compile(&c, source);
        assert_eq!(run(&release).unwrap(), 42);
        let (s, b) = native_profile_request(&c, "@core-debug", source);
        let Value::U64(code) = s else {
            panic!("unexpected status")
        };
        assert_eq!(code & 1023, 106, "{source}: {code}");
        assert!(b.is_none());
    }
    let source = "#[expect(computation)]fn main()->u64{#[expect(branch)]if true{return 20+22;}else{return 0;}}";
    for marker in ["@core-release", "@core-debug"] {
        let mut bundle = marker.as_bytes().to_vec();
        bundle.extend(framed(source, &[]));
        let cap = bundle.len() * 32 + 32768;
        let (s, b, d) =
            natk_core::execute_with_artifact_and_diagnostics(&c, 2_000_000_000, Some(bundle), cap)
                .unwrap();
        assert_eq!(s, Value::U64(0));
        let bytes = b.unwrap().into_bytes();
        assert_eq!(run(&bytes).unwrap(), 42);
        assert_eq!(count_conditional(&bytes) > 0, marker == "@core-debug");
        let rows = d
            .map(|r| r.rows().map(|x| (x.property, x.status)).collect::<Vec<_>>())
            .unwrap_or_default();
        if marker == "@core-debug" {
            assert_eq!(rows, [(1, 106), (2, 106)]);
        } else {
            // Combined terminal-value lowering really removes the formerly
            // retained synthetic sentinel. Verify both actual final policies.
            assert!(rows.is_empty(), "release rows {rows:?}");
            for p in Parser::new(0).parse_all(&bytes) {
                if let Payload::CodeSectionEntry(body) = p.unwrap() {
                    assert!(
                        body.get_operators_reader()
                            .unwrap()
                            .into_iter()
                            .all(|op| matches!(
                                op.unwrap(),
                                Operator::Block { .. } | Operator::I64Const { .. } | Operator::End
                            ))
                    );
                }
            }
            let plain = "fn main()->u64{if true{return 20+22;}else{return 0;}}";
            let (status, plain_bytes) = native_profile_request(&c, marker, plain);
            assert_eq!(status, Value::U64(0));
            assert_eq!(bytes, plain_bytes.unwrap());
            let required = source.replace("expect", "require");
            let (status, required_bytes) = native_profile_request(&c, marker, &required);
            assert_eq!(status, Value::U64(0));
            assert_eq!(bytes, required_bytes.unwrap());
        }
    }
}

#[test]
fn native_debug_retains_semantic_owner_facts_and_checked_traps() {
    let c = compiler();
    for marker in ["@core-release", "@core-debug"] {
        for source in [
            "#[noncopy] enum E {Owned(u64)}fn take(e:E)->u64{match e{E::Owned(n)=>{return n;},}}fn main()->u64{let e:E=E::Owned(42);let mut n:u64=0;if true{n=take(e);}return n;}",
            "#[noncopy] enum E {Owned(u64)}fn take(e:E)->u64{match e{E::Owned(n)=>{return n;},}}fn main()->u64{let e:E=E::Owned(42);let mut n:u64=0;if false{n=take(e);}return take(e);}",
            "enum E{A(u64),B}fn main()->u64{match E::A(42){E::A(n)=>{return n;},E::B=>{return 1/0;},}}",
        ] {
            let (s, b) = native_profile_request(&c, marker, source);
            assert_eq!(s, Value::U64(0), "{marker} {source}");
            assert_eq!(run(&b.unwrap()).unwrap(), 42);
        }
        for source in [
            "fn main()->u64{if false{return missing;}return 42;}",
            "fn main()->u64{if false{let e:E=E::Owned(1);}return 42;}#[noncopy]enum E{Owned(u64)}",
        ] {
            let (s, b) = native_profile_request(&c, marker, source);
            assert_ne!(s, Value::U64(0));
            assert!(b.is_none());
        }
        let (s, b) =
            native_profile_request(&c, marker, "fn main()->u64{return 18446744073709551615+1;}");
        assert_eq!(s, Value::U64(0));
        assert!(run(&b.unwrap()).is_err());
    }
}
#[test]
fn native_debug_unimplemented_target_and_effect_publish_no_artifact() {
    let c = compiler();
    for (marker, source) in [
        ("@wasi-p1-debug", "fn main()->u64{return 42;}"),
        ("@wasi-p2-debug", "fn main()->u64{return 42;}"),
        ("@wasi-p3-debug", "fn main()->u64{return 42;}"),
        (
            "@core-debug",
            "async fn main()->u64{let n=await test::pending_once(42);return n;}",
        ),
    ] {
        let (s, b) = native_profile_request(&c, marker, source);
        assert_eq!(s, Value::U64(108));
        assert!(b.is_none());
    }
}

#[test]
fn native_debug_finite_dispatch_preserves_source_arms_and_owner_facts() {
    let c = compiler();
    for source in [
        "fn main()->u64{return match 7{7=>42,_=>1/0};}",
        "fn f(c:u64)->u64{return match c{0=>42,1=>42,_=>42};}fn main()->u64{let mut c:u64=1;return f(c);}",
        "#[noncopy]enum E{A(u64)}fn consume(e:E)->u64{match e{E::A(n)=>{return n;},}}fn main()->u64{let e:E=E::A(42);return match true{true=>consume(e),false=>0};}",
    ] {
        let r = compile(&c, source);
        assert_eq!(run(&r).unwrap(), 42);
        let (s, b) = native_profile_request(&c, "@core-debug", source);
        assert_eq!(s, Value::U64(0), "{source}");
        let d = b.unwrap();
        assert_eq!(run(&d).unwrap(), 42);
        assert!(count_conditional(&d) > count_conditional(&r), "{source}");
    }
    let required = "#[require(branch)]fn main()->u64{return match 7{7=>42,_=>1/0};}";
    assert_eq!(run(&compile(&c, required)).unwrap(), 42);
    let (s, b) = native_profile_request(&c, "@core-debug", required);
    assert_ne!(s, Value::U64(0));
    assert!(b.is_none());
}

#[test]
fn native_debug_state_match_keeps_actual_loop_and_transition() {
    let c = compiler();
    let source = "enum State{First,Body}fn parse(state:State)->bool{return 'parse: match state{State::First=>{continue 'parse State::Body;},State::Body=>{break 'parse true;},};}fn main()->u64{if parse(State::First){return 42;}return 0;}";
    let release = compile(&c, source);
    assert_eq!(run(&release).unwrap(), 42);
    let (s, b) = native_profile_request(&c, "@core-debug", source);
    assert_eq!(s, Value::U64(0));
    let debug = b.unwrap();
    assert_eq!(run(&debug).unwrap(), 42);
    let loops = |bytes: &[u8]| {
        Parser::new(0)
            .parse_all(bytes)
            .map(|p| match p.unwrap() {
                Payload::CodeSectionEntry(b) => b
                    .get_operators_reader()
                    .unwrap()
                    .into_iter()
                    .filter(|op| matches!(op, Ok(Operator::Loop { .. })))
                    .count(),
                _ => 0,
            })
            .sum::<usize>()
    };
    assert_eq!(loops(&release), 0);
    assert!(loops(&debug) > 0);
    let required = source.replace("fn parse", "#[require(branch)]fn parse");
    assert!(
        native_profile_request(&c, "@core-release", &required)
            .1
            .is_some()
    );
    let (s, b) = native_profile_request(&c, "@core-debug", &required);
    assert_ne!(s, Value::U64(0));
    assert!(b.is_none());
}

#[test]
fn native_debug_finite_and_state_preserve_priority_errors_and_real_transition() {
    let c = compiler();
    for marker in ["@core-release", "@core-debug"] {
        for source in [
            "fn main()->u64{return match 0x50{0x41..=0x5a=>42,0x50=>1/0,_=>0};}",
            "fn next()->u64{let mut n:u64=0;n=n+1;return n;}fn parse(s:u64)->u64{return 'parse: match s{0=>{continue 'parse next();},1=>{break 'parse 42;},_=>{break 'parse 1/0;},};}fn main()->u64{return parse(0);}",
        ] {
            let (s, b) = native_profile_request(&c, marker, source);
            assert_eq!(s, Value::U64(0));
            assert_eq!(run(&b.unwrap()).unwrap(), 42);
        }
        for invalid in [
            "fn main()->u64{return match 5{_=>2,5=>false};}",
            "fn main()->u64{return 'm: match 0{0=>{continue 'other 1;},_=>{break 'm 42;},};}",
            "fn main()->u64{return 'm: match 0{0=>{continue 'm true;},_=>{break 'm 42;},};}",
        ] {
            let (s, b) = native_profile_request(&c, marker, invalid);
            assert_ne!(s, Value::U64(0));
            assert!(b.is_none());
        }
        let (s, b) =
            native_profile_request(&c, marker, "fn main()->u64{return match 7{7=>1/0,_=>42};}");
        assert_eq!(s, Value::U64(0));
        assert!(run(&b.unwrap()).is_err());
    }
}

#[test]
fn native_debug_terminal_interest_preserves_actual_computation_and_protocol() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    let source = "async fn main()->u64{return await test::pending_once(20+22);}";
    for marker in ["@core-release", "@core-debug"] {
        let (status, bytes) = native_profile_request(&c, marker, source);
        assert_eq!(status, Value::U64(0), "{marker}");
        let bytes = bytes.unwrap();
        wasmparser::Validator::new().validate_all(&bytes).unwrap();
        let mut additions = 0;
        let mut calls = Vec::new();
        for payload in Parser::new(0).parse_all(&bytes) {
            match payload.unwrap() {
                Payload::CodeSectionEntry(body) => {
                    for op in body.get_operators_reader().unwrap() {
                        match op.unwrap() {
                            Operator::I64Add => additions += 1,
                            Operator::Call { function_index } => calls.push(function_index),
                            _ => {}
                        }
                    }
                }
                Payload::MemorySection(_)
                | Payload::GlobalSection(_)
                | Payload::TableSection(_)
                | Payload::DataSection(_) => panic!("hidden guest backing"),
                _ => {}
            }
        }
        assert_eq!(additions > 0, marker == "@core-debug");
        assert_eq!(calls, [0, 1]);
        let (v, report) =
            execute_with_report(&load_bootstrap_artifact(bytes).unwrap(), 100_000).unwrap();
        assert_eq!(v, Value::U64(42));
        assert_eq!(
            (report.pending, report.registrations, report.resumes),
            (1, 1, 1)
        );
        assert_eq!(
            (report.saved_scalar_lanes, report.restored_scalar_lanes),
            (0, 0)
        );
        let (status, bytes) =
            native_profile_request(&c, marker, &format!("#[require(no_suspend)]{source}"));
        assert_ne!(status, Value::U64(0));
        assert!(bytes.is_none());
    }
}

#[test]
fn native_debug_terminal_interest_retains_branch_and_rejects_invalid_owners() {
    use natk_core::{execute_with_report, load_bootstrap_artifact};
    use wasmparser::{Operator, Parser, Payload};
    let c = compiler();
    let source =
        "async fn main()->u64{let b:bool=false&&true;return await test::pending_once(42);}";
    for marker in ["@core-release", "@core-debug"] {
        let (status, bytes) = native_profile_request(&c, marker, source);
        assert_eq!(status, Value::U64(0));
        let bytes = bytes.unwrap();
        let mut branches = 0;
        for payload in Parser::new(0).parse_all(&bytes) {
            if let Payload::CodeSectionEntry(body) = payload.unwrap() {
                for op in body.get_operators_reader().unwrap() {
                    if matches!(op.unwrap(), Operator::If { .. }) {
                        branches += 1;
                    }
                }
            }
        }
        assert_eq!(branches > 0, marker == "@core-debug");
        let (v, report) =
            execute_with_report(&load_bootstrap_artifact(bytes).unwrap(), 100_000).unwrap();
        assert_eq!(v, Value::U64(42));
        assert_eq!(
            (report.pending, report.registrations, report.resumes),
            (1, 1, 1)
        );
        let trap = "async fn main()->u64{return await test::pending_once(18446744073709551615+1);}";
        let (status, bytes) = native_profile_request(&c, marker, trap);
        assert_eq!(status, Value::U64(0));
        assert!(
            execute_with_report(&load_bootstrap_artifact(bytes.unwrap()).unwrap(), 100_000)
                .is_err()
        );
        for invalid in [
            "async fn main()->u64{let test:u64=3;return await test::pending_once(42);}",
            "#[noncopy] enum E{V(u64)}async fn main()->u64{let e:E=E::V(1);return await test::pending_once(42);}",
            "async fn main()->u64{return await test::pending_once(true);}",
            "async fn main()->u64{let b:bool=false&&(unknown>0);return await test::pending_once(42);}",
        ] {
            let (status, bytes) = native_profile_request(&c, marker, invalid);
            assert_ne!(status, Value::U64(0), "{invalid}");
            assert!(bytes.is_none());
        }
    }
}

#[test]
fn native_profile_composes_real_terminal_value_and_owner_lowering() {
    let c = compiler();
    let direct = "fn main()->u64{return 42;}";
    let (_, release) = native_profile_request(&c, "@core-release", direct);
    let (_, debug) = native_profile_request(&c, "@core-debug", direct);
    let r = release.unwrap();
    let d = debug.unwrap();
    let ops = |bytes: &[u8]| {
        let mut returns = 0;
        let mut traps = 0;
        for p in Parser::new(0).parse_all(bytes) {
            if let Payload::CodeSectionEntry(b) = p.unwrap() {
                for op in b.get_operators_reader().unwrap() {
                    match op.unwrap() {
                        Operator::Return => returns += 1,
                        Operator::Unreachable => traps += 1,
                        _ => {}
                    }
                }
            }
        }
        (returns, traps)
    };
    assert_eq!(ops(&r), (0, 0));
    assert_eq!(ops(&d), (1, 1));
    assert_eq!(run(&r).unwrap(), 42);
    assert_eq!(run(&d).unwrap(), 42);
    for (source, value) in [
        (
            "#[noncopy]enum Counter{Count(u64)}fn update(c:&mut Counter,b:bool)->u64{if b{c.payload=c.payload+1;return c.payload;}else{c.payload=c.payload+2;return c.payload;}}fn take(c:Counter)->u64{match c{Counter::Count(n)=>{return n;},}}fn main()->u64{let mut c:Counter=Counter::Count(40);let mut b:bool=true;let n=update(&mut c,b);return n+take(c);}",
            82,
        ),
        (
            "#[noncopy]enum In{A(u64),B(u64)}#[noncopy]enum Out{A(u64),B(u64)}fn choose(c:In)->Out{match c{In::A(n)=>{return Out::A(n);},In::B(n)=>{return Out::B(n);},}}fn take(c:Out)->u64{match c{Out::A(n)=>{return n;},Out::B(n)=>{return n;},}}fn main()->u64{let c=In::B(42);return take(choose(c));}",
            42,
        ),
    ] {
        let (s, r) = native_profile_request(&c, "@core-release", source);
        assert_eq!(s, Value::U64(0));
        let (s, d) = native_profile_request(&c, "@core-debug", source);
        assert_eq!(s, Value::U64(0));
        let r = r.unwrap();
        let d = d.unwrap();
        assert_eq!(run(&r).unwrap(), value);
        assert_eq!(run(&d).unwrap(), value);
        assert!(ops(&d).0 > ops(&r).0, "real debug returns must survive");
    }
    let source = "#[require(computation)]fn main()->u64{if true{return 42;}else{return 0;}}";
    let (s, b) = native_profile_request(&c, "@core-release", source);
    assert_eq!(s, Value::U64(0));
    assert_eq!(run(&b.unwrap()).unwrap(), 42);
    let (s, b) = native_profile_request(&c, "@core-debug", source);
    assert_ne!(s, Value::U64(0));
    assert!(b.is_none());
}

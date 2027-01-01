use natk_core::{
    Artifact, STANDARD_MODULES, SourceModule, Value, compile_with_modules,
    execute_with_input_and_storage,
};
const MODULES: &[SourceModule<'static>] = &[
    SourceModule {
        path: "bootstrap::unicode",
        source: include_str!("../../bootstrap/unicode.nk"),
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
        path: "bootstrap::parser",
        source: include_str!("../../bootstrap/parser.nk"),
    },
    SourceModule {
        path: "bootstrap::syntax",
        source: include_str!("../../bootstrap/syntax.nk"),
    },
    SourceModule {
        path: "bootstrap::module_parser",
        source: include_str!("../../bootstrap/module_parser.nk"),
    },
];
const DRIVER: &str = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use alloc::words::Provider;
use alloc::words::Block;
use alloc::words::ProviderResult;
use alloc::words::BlockResult;
use alloc::words::Closing;
use alloc::words::open;
use alloc::words::allocate;
use alloc::words::close;
use alloc::words::finish;
use bootstrap::resolve::Resolution;
use bootstrap::resolve::build;
use bootstrap::resolve::record_field;
use bootstrap::resolve::lookup;
use bootstrap::resolve::find_module;
use bootstrap::resolve::find_associated;
use bootstrap::resolve::method_impl_parameters;
use bootstrap::syntax::Parsed;
use bootstrap::module_parser::impl_parameter_at;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn check(s:&Input,b:&mut Block)->u64{
    let r:Resolution=build(&s,&mut b);
    if r.code!=0{return r.code;}
    QUERY
}
fn run(s:&Input,p:&Provider)->u64{
    match allocate(&p,16384){
        BlockResult::Ok(b)=>{let mut table:Block=b;let result:u64=check(&s,&mut table);close(table);return result;},
        BlockResult::Err(e)=>{return 900;},
    }
}
fn go(s:&Input)->u64{match open(){ProviderResult::Ok(p)=>{let v:u64=run(&s,&p);return v+settle(p);},ProviderResult::Err(e)=>{return 901;},}}
fn main()->u64{match acquire(){Open::Ok(s)=>{let v:u64=go(&s);release(s);return v;},Open::Err(e)=>{return 902;},}}
"#;
fn artifact(query: &str) -> Artifact {
    let source = include_str!("../../bootstrap/resolve.nk");
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    registry.push(SourceModule {
        path: "bootstrap::resolve",
        source,
    });
    registry.push(SourceModule {
        path: "bootstrap::typed_contract",
        source: include_str!("../../bootstrap/typed_contract.nk"),
    });
    compile_with_modules(&DRIVER.replace("QUERY", query), &registry).unwrap()
}
fn bundle(units: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (path, source) in units {
        out.extend_from_slice(format!("{path}\n{}\n", source.len()).as_bytes());
        out.extend_from_slice(source.as_bytes());
        out.extend_from_slice(b"\n@\n");
    }
    out
}
fn run(a: &Artifact, bytes: Vec<u8>) -> u64 {
    match execute_with_input_and_storage(a, 2_000_000_000, bytes, 16384).unwrap() {
        Value::U64(v) => v,
        _ => panic!("expected scalar"),
    }
}
#[test]
fn trait_resolver_stage0_stays_inside_physical_result_limit() {
    // Compile the actual resolver through the independent Rust Stage0
    // verifier. Logical aggregate width alone is insufficient: borrowed
    // Input contributes a physical result lane as well.
    let a = artifact("return 0;");
    use wasmparser::{Parser, Payload, ValType};
    for payload in Parser::new(0).parse_all(a.wasm()) {
        if let Payload::TypeSection(types) = payload.unwrap() {
            for ty in types.into_iter_err_on_gc_types() {
                let ty = ty.unwrap();
                assert!(ty.results().len() <= 16);
                assert!(ty.params().iter().chain(ty.results()).all(|v|
                    matches!(v, ValType::I32 | ValType::I64)));
            }
        }
    }
    let valid = "trait Value{fn value(x:Self)->u64;}#[copy]struct Counter{count:u64}impl Value for Counter{fn value(x:Self)->u64{return x.count;}}fn main()->u64{return 42;}";
    assert_eq!(run(&a, bundle(&[("", valid)])), 0);
    // Ensure reducing an internal parameter record does not remove actual
    // signature comparison or nominal type validation.
    let bad = valid.replace("fn value(x:Self)->u64{return x.count;}",
                            "fn value(x:Self)->bool{return true;}");
    assert_ne!(run(&a, bundle(&[("", &bad)])), 0);
}

#[test]
fn module_alias_resolves_to_distinct_stable_declarations() {
    let root = "use a::Thing as One; use b::Thing as Two; fn main()->u64{return 1;}";
    let input = bundle(&[
        ("", root),
        ("a", "pub enum Thing{Yes}"),
        ("b", "pub enum Thing{Yes}"),
    ]);
    let offset = input
        .windows(root.len())
        .position(|s| s == root.as_bytes())
        .unwrap();
    let one = offset + root.find("One").unwrap();
    let two = offset + root.find("Two").unwrap();
    let query = format!(
        "let a:u64=lookup(&s,&b,0,{one},{});let c:u64=lookup(&s,&b,0,{two},{});if a==c||a==18446744073709551615||c==18446744073709551615{{return 99;}}if record_field(&b,a,6)!=64||record_field(&b,c,6)!=64{{return 98;}}return 0;",
        one + 3,
        two + 3
    );
    assert_eq!(run(&artifact(&query), input), 0);
}
#[test]
fn rejects_bad_imports_privacy_and_bundle_boundaries() {
    let a = artifact("return 0;");
    let cases = [
        ("use missing::f; fn main(){}", 4),
        ("use m::missing; fn main(){}", 5),
        ("use m::secret; fn main(){}", 6),
        ("use m::f; use m::f; fn main(){}", 7),
        ("use m::f as u64; fn main(){}", 7),
        ("use m::f; fn f(){} fn main(){}", 7),
    ];
    for (root, code) in cases {
        assert_eq!(
            run(
                &a,
                bundle(&[("", root), ("m", "pub fn f(){} fn secret(){}")])
            ),
            code,
            "{root}"
        );
    }
    assert_eq!(
        run(
            &a,
            bundle(&[
                ("", "fn main(){}"),
                ("m", "pub fn f(){}"),
                ("m", "pub fn g(){}")
            ])
        ),
        3
    );
    assert_eq!(
        run(
            &a,
            bundle(&[("", "fn main(){} /*"), ("m", "/* */ pub fn f(){}")])
        ),
        2
    );
    let mut malformed = bundle(&[("", "fn main(){}")]);
    malformed.pop();
    assert_eq!(run(&a, malformed), 1);
}
#[test]
fn actual_transitive_bootstrap_registry_resolves_without_path_special_cases() {
    let a = artifact("return 0;");
    let mut entries = vec![("", "use bootstrap::module_parser::digest; fn main(){}")];
    for m in MODULES {
        entries.push((m.path, m.source));
    }
    for m in STANDARD_MODULES {
        // Ordinary transitive bundle has no private typed test request.
        // Exact typed modules are intentionally rejected by that mode.
        if !matches!(m.path,"alloc::typed"|"alloc::typed::test_owner"){
            entries.push((m.path, m.source));
        }
    }
    entries.extend_from_slice(&[
        (
            "bootstrap::semantic",
            include_str!("../../bootstrap/semantic.nk"),
        ),
        (
            "bootstrap::wasm_writer",
            include_str!("../../bootstrap/wasm_writer.nk"),
        ),
        (
            "bootstrap::emitter",
            include_str!("../../bootstrap/emitter.nk"),
        ),
        (
            "bootstrap::artifact_verify",
            include_str!("../../bootstrap/artifact_verify.nk"),
        ),
        (
            "bootstrap::resolve",
            include_str!("../../bootstrap/resolve.nk"),
        ),
        (
            "bootstrap::typed_contract",
            include_str!("../../bootstrap/typed_contract.nk"),
        ),
    ]);
    assert_eq!(run(&a, bundle(&entries)), 0);
}

#[test]
fn cyclic_imports_and_scoped_bindings_resolve_without_root_capture() {
    let root = "use a::f as entry; fn hidden(){} fn main(){}";
    let a = "use b /* trivia */ :: g as local; pub fn f(){}";
    let b = "use a::f; pub fn g(){}";
    let data = bundle(&[("", root), ("a", a), ("b", b)]);
    let root_pos = data
        .windows(root.len())
        .position(|s| s == root.as_bytes())
        .unwrap();
    let a_pos = data
        .windows(a.len())
        .position(|s| s == a.as_bytes())
        .unwrap();
    let local = a_pos + a.find("local").unwrap();
    let hidden = root_pos + root.find("hidden").unwrap();
    let module_path = data
        .windows(3)
        .position(|s| s == b"a\n4")
        .unwrap_or_else(|| data.windows(3).position(|s| s == b"@\na").unwrap() + 2);
    let query = format!(
        "let a:u64=find_module(&s,&b,{module_path},{});if a==18446744073709551615{{return 99;}}if lookup(&s,&b,a,{local},{})==18446744073709551615{{return 98;}}if lookup(&s,&b,a,{hidden},{})!=18446744073709551615{{return 97;}}return 0;",
        module_path + 1,
        local + 5,
        hidden + 6
    );
    assert_eq!(run(&artifact(&query), data), 0);
}
#[test]
fn length_prefix_allows_literal_delimiter_and_checks_integer_overflow() {
    let a = artifact("return 0;");
    assert_eq!(
        run(
            &a,
            bundle(&[
                ("", "fn main(){} /*\n@\n*/"),
                ("m", "pub fn f(){} // trailing comment")
            ])
        ),
        0
    );
    assert_eq!(run(&a, b"\n18446744073709551616\n\n@\n".to_vec()), 1);
    assert_eq!(run(&a, b"\n18446744073709551615\n\n@\n".to_vec()), 1);
}

#[test]
fn actual_generic_method_registry_links_exact_parent_and_owner_separately() {
    let source = "#[copy]struct Box<T>{v:T}impl<U> Box<U>{pub fn tag<V>(x:Self,y:V)->U{return x.v;}}fn main()->u64{return 42;}";
    let bytes = bundle(&[("", source)]);
    let offset = format!("\n{}\n", source.len()).len();
    let a = offset + source.find("Box").unwrap();
    let m = offset + source.find("tag").unwrap();
    let u = offset + source.find("impl<U>").unwrap() + "impl<".len();
    let q = format!(
        r#"
      let owner:u64=lookup(&s,&b,0,{a},{b});
      let method:u64=find_associated(&s,&b,0,owner,{m},{end});
      if owner==18446744073709551615||method==18446744073709551615{{return 101;}}
      if record_field(&b,method,0)!=5||record_field(&b,method,8)!=owner{{return 102;}}
      if lookup(&s,&b,0,{m},{end})!=18446744073709551615{{return 103;}}
      let parent:u64=record_field(&b,method,9);
      if parent==0||parent==18446744073709551615{{return 104;}}
      if record_field(&b,parent-1,0)!=4||record_field(&b,parent-1,8)!=owner{{return 105;}}
      match method_impl_parameters(&s,&b,method){{
        Parsed::Ok(p)=>{{
          if p.count!=1{{return 106;}}
          match impl_parameter_at(&s,p,0){{
            Parsed::Ok(v)=>{{if v.name_start!={u}||v.name_end!={ue}||v.aux!=0{{return 107;}}}},
            Parsed::Err(e)=>{{return 108;}},
          }}
        }},
        Parsed::Err(e)=>{{return 109;}},
      }}
      return 0;
    "#,
        b = a + 3,
        end = m + 3,
        ue = u + 1
    );
    assert_eq!(run(&artifact(&q), bytes), 0);
}

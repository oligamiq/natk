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
    SourceModule {
        path: "bootstrap::resolve",
        source: include_str!("../../bootstrap/resolve.nk"),
    },
    SourceModule {
        path: "bootstrap::typed_contract",
        source: include_str!("../../bootstrap/typed_contract.nk"),
    },
    SourceModule {
        path: "bootstrap::layout",
        source: include_str!("../../bootstrap/layout.nk"),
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
use bootstrap::resolve::lookup;
use bootstrap::layout::LayoutResult;
use bootstrap::layout::collect_resolved_layouts;
use bootstrap::layout::type_lookup;
use bootstrap::layout::type_kind;
use bootstrap::signatures::SignatureResult;
use bootstrap::signatures::collect;
use bootstrap::signatures::find_callable;
use bootstrap::signatures::find_callsite;
use bootstrap::signatures::parameter_at;
use bootstrap::signatures::record_field;
use bootstrap::signatures::callable_count;
use bootstrap::signatures::host_count;
use bootstrap::signatures::record_count;
use bootstrap::signatures::primitive_name;
use bootstrap::signatures::primitive_abi;
fn check(s:&Input,symbols:&mut Block,types:&mut Block,sigs:&mut Block)->u64{
    let r:Resolution=build(&s,&mut symbols);if r.code!=0{return 100+r.code;}
    let l:LayoutResult=collect_resolved_layouts(&s,&symbols,&mut types);if l.code!=0{return 200+l.code;}
    let collected:SignatureResult=collect(&s,&symbols,&mut types,&mut sigs);if collected.code!=0{return collected.code;}
    QUERY
}
fn third(s:&Input,p:&Provider,a:&mut Block,b:&mut Block)->u64{
    match allocate(&p,16384){BlockResult::Ok(c)=>{let mut sigs:Block=c;let v:u64=check(&s,&mut a,&mut b,&mut sigs);close(sigs);return v;},BlockResult::Err(e)=>{return 901;},}
}
fn second(s:&Input,p:&Provider,a:&mut Block)->u64{
    match allocate(&p,16384){BlockResult::Ok(b)=>{let mut types:Block=b;let v:u64=third(&s,&p,&mut a,&mut types);close(types);return v;},BlockResult::Err(e)=>{return 902;},}
}
fn first(s:&Input,p:&Provider)->u64{
    match allocate(&p,16384){BlockResult::Ok(a)=>{let mut symbols:Block=a;let v:u64=second(&s,&p,&mut symbols);close(symbols);return v;},BlockResult::Err(e)=>{return 903;},}
}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn go(s:&Input)->u64{match open(){ProviderResult::Ok(p)=>{let v:u64=first(&s,&p);return v+settle(p);},ProviderResult::Err(e)=>{return 904;},}}
fn main()->u64{match acquire(){Open::Ok(s)=>{let v:u64=go(&s);release(s);return v;},Open::Err(e)=>{return 905;},}}
"#;
fn artifact(query: &str) -> Artifact {
    artifact_with_capacity(query, 16384)
}
fn artifact_with_capacity(query: &str, capacity: usize) -> Artifact {
    let source = include_str!("../../bootstrap/signatures.nk");
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    registry.push(SourceModule {
        path: "bootstrap::signatures",
        source,
    });
    compile_with_modules(
        &DRIVER
            .replace("QUERY", query)
            .replace("16384", &capacity.to_string()),
        &registry,
    )
    .unwrap()
}
fn bundle(modules: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (path, source) in modules {
        out.extend_from_slice(format!("{path}\n{}\n", source.len()).as_bytes());
        out.extend_from_slice(source.as_bytes());
        out.extend_from_slice(b"\n@\n");
    }
    out
}
fn run(a: &Artifact, modules: &[(&str, &str)]) -> u64 {
    run_with_capacity(a, modules, 16384)
}
fn run_with_capacity(a: &Artifact, modules: &[(&str, &str)], capacity: usize) -> u64 {
    match execute_with_input_and_storage(a, 2_000_000_000, bundle(modules), capacity * 3).unwrap() {
        Value::U64(v) => v,
        _ => panic!("expected u64"),
    }
}
#[test]
fn imported_nominal_parameters_keep_order_and_owner_mode() {
    let root =
        "use m::Input as R; fn main()->u64{return 0;} fn f(a:&R,b:&mut R,c:bool)->u64{return 1;}";
    let offset = format!("\n{}\n", root.len()).len() + root.find("fn f").unwrap() + 3;
    let query = format!(
        "let sym:u64=lookup(&s,&symbols,0,{offset},{});let f:u64=find_callable(&sigs,sym);if record_field(&sigs,f,5)!=1||record_field(&sigs,f,7)!=3{{return 99;}}let a:u64=parameter_at(&sigs,f,0);let b:u64=parameter_at(&sigs,f,1);let c:u64=parameter_at(&sigs,f,2);if record_field(&sigs,a,5)!=record_field(&sigs,b,5)||record_field(&sigs,a,6)!=1||record_field(&sigs,b,6)!=2||record_field(&sigs,c,5)!=2{{return 98;}}return 0;",
        offset + 1
    );
    assert_eq!(
        run(
            &artifact(&query),
            &[("", root), ("m", "pub resource Input;")]
        ),
        0
    );
}
#[test]
fn rejects_incomplete_unknown_and_wrong_role_host_contracts() {
    let a = artifact("return 0;");
    for (src, code) in [
        ("fn main(){} #[host(unknown)] extern fn bad();", 4),
        (
            "pub resource R; #[noncopy] enum O{Ok(R),Err(u64)} #[host(input_open)] extern fn open()->O; fn main()->u64{return 0;}",
            5,
        ),
        ("fn main(){} fn f(a:&u64){}", 2),
        ("fn main(a:u64){}", 3),
        ("fn main(){} fn f(a:bool,a:u64){}", 3),
    ] {
        assert_eq!(run(&a, &[("", src)]), code, "{src}");
    }
    let input = include_str!("../../library/std/io/input.nk");
    let wrong = input.replace("input:&Input,at:u64", "input:&mut Input,at:u64");
    assert_eq!(
        run(
            &a,
            &[
                ("", "fn main()->u64{return 0;}"),
                ("std::io::input", &wrong)
            ]
        ),
        6
    );
    let wrong = input.replace(
        "pub enum Open { Ok(Input), Err(u64) }",
        "pub enum Open { Ok(u64), Err(u64) }",
    );
    assert_eq!(
        run(
            &a,
            &[
                ("", "fn main()->u64{return 0;}"),
                ("std::io::input", &wrong)
            ]
        ),
        6
    );
    let duplicate = format!("{input}\n#[host(input_len)] extern fn another(s:&Input)->u64;");
    assert_eq!(
        run(
            &a,
            &[
                ("", "fn main()->u64{return 0;}"),
                ("std::io::input", &duplicate)
            ]
        ),
        5
    );
}
#[test]
fn actual_bootstrap_backing_signatures_and_host_indices() {
    let query = "if host_count(&sigs)!=15||callable_count(&sigs)<50{return 99;}let mut i:u64=0;let mut imports:u64=0;let mut functions:u64=15;let mut mask:u64=0;while i<record_count(&sigs){if record_field(&sigs,i,0)==1{let prim:u64=record_field(&sigs,i,10);let idx:u64=record_field(&sigs,i,11);if prim!=0{if idx!=imports{return 98;}if prim>15||(mask&(1<<prim))!=0{return 96;}mask=mask|(1<<prim);imports=imports+1;}else{if idx!=functions{return 97;}functions=functions+1;}}i=i+1;}if imports!=15||mask!=65534{return 95;}return 0;";
    let mut sources = vec![("", "fn main()->u64{return 0;}")];
    for m in MODULES {
        sources.push((m.path, m.source));
    }
    sources.extend_from_slice(&[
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
            "bootstrap::signatures",
            include_str!("../../bootstrap/signatures.nk"),
        ),
        (
            "std::io::input",
            include_str!("../../library/std/io/input.nk"),
        ),
        ("alloc::words", include_str!("../../library/alloc/words.nk")),
        (
            "alloc::publish",
            include_str!("../../library/alloc/publish.nk"),
        ),
        (
            "alloc::diagnostics",
            include_str!("../../library/alloc/diagnostics.nk"),
        ),
    ]);
    // Derive an explicit caller reservation from the actual framed source,
    // just as the production bootstrap driver does. A fixed 16K-word
    // signature test table is no longer sufficient for the grown compiler.
    // This changes only the test caller's supplied Provider budget.
    let capacity = bundle(&sources).len() + 512;
    let a = artifact_with_capacity(query, capacity);
    assert_eq!(run_with_capacity(&a, &sources, capacity), 0);
}

#[test]
fn optional_diagnostics_capability_requires_full_backing_and_same_publication_owner() {
    let a = artifact(
        "let mut i:u64=0;let mut n:u64=0;let mut mask:u64=0;while i<record_count(&sigs){if record_field(&sigs,i,0)==1{let prim:u64=record_field(&sigs,i,10);if prim!=0{if prim>15||record_field(&sigs,i,11)!=n{return 99;}mask=mask|(1<<prim);n=n+1;}}i=i+1;}let name:str16=primitive_name(15);let abi:str16=primitive_abi(15);let expected:str16=\"block_report\";let ns:str16=\"natk.diag.v1\";if name.byte_len!=expected.byte_len||abi.byte_len!=ns.byte_len{return 98;}let mut k:u64=0;while k<name.byte_len{if name[k]!=expected[k]{return 97;}k=k+1;}k=0;while k<abi.byte_len{if abi[k]!=ns[k]{return 96;}k=k+1;}return mask;",
    );
    let checker = artifact("return 0;");
    let input = include_str!("../../library/std/io/input.nk");
    let words = include_str!("../../library/alloc/words.nk");
    let publication = include_str!("../../library/alloc/publish.nk");
    let diag = include_str!("../../library/alloc/diagnostics.nk");
    let root = "fn main()->u64{return 0;}";
    let full = [
        ("", root),
        ("std::io::input", input),
        ("alloc::words", words),
        ("alloc::publish", publication),
        ("alloc::diagnostics", diag),
    ];
    assert_eq!(run(&a, &full), 65534);
    // Optional truncate can be omitted from the original storage ABI.
    let old_words = words
        .lines()
        .filter(|line| !line.contains("truncate"))
        .collect::<Vec<_>>()
        .join("\n");
    let base = [
        ("", root),
        ("std::io::input", input),
        ("alloc::words", &old_words),
        ("alloc::publish", publication),
        ("alloc::diagnostics", diag),
    ];
    assert_eq!(run(&a, &base), 49150);
    for incomplete in [
        vec![
            ("", root),
            ("alloc::words", words),
            ("alloc::publish", publication),
            ("alloc::diagnostics", diag),
        ],
        vec![
            ("", root),
            ("std::io::input", input),
            ("alloc::words", words),
            (
                "alloc::diagnostics",
                "use alloc::words::Block; #[noncopy] enum Publication{Ok,Err(Block)} #[host(block_report)] extern fn report_host(block:Block)->Publication;",
            ),
        ],
    ] {
        assert_eq!(run(&checker, &incomplete), 5);
    }
    for (wrong, expected) in [
        (
            diag.replace("block:Block)->Publication;", "block:&Block)->Publication;"),
            6,
        ),
        (
            diag.replace("block:Block)->Publication;", "block:Block)->u64;"),
            6,
        ),
        (diag.replace("extern fn", "extern async fn"), 4),
        (
            diag.replace(
                "use alloc::publish::Publication;",
                "#[noncopy] enum Publication{Ok,Err(Block)}",
            ),
            6,
        ),
        (
            format!("{diag}\n#[host(block_report)] extern fn other(b:Block)->Publication;"),
            5,
        ),
    ] {
        let invalid = [
            ("", root),
            ("std::io::input", input),
            ("alloc::words", words),
            ("alloc::publish", publication),
            ("alloc::diagnostics", &wrong),
        ];
        assert_eq!(run(&checker, &invalid), expected, "{wrong}");
    }
}
// Append to natk-core/tests/bootstrap_signatures.rs.
// Independent readback of the classifier from the validated actual host-role
// registry using the Natk-authored compiler's layout code.
#[test]
fn native_task_role_classification_is_structural_not_name_based() {
    let root = r#"
use std::task::test::TestOp as OwnedOp;
use std::task::test::TestPair as OwnedPair;
use std::task::test::TestWinner as OwnedWinner;
use std::task::test::TestPool as OwnedPool;
use inner::Inner as ImportedInner;
#[noncopy]enum Outer{Held(ImportedInner),Empty}
#[noncopy]enum TestOp{Held(u64)}
#[noncopy]enum PoolWrapped{Held(OwnedPool),Empty}
fn main()->u64{return 0;}
"#;
    let inner = r#"
use std::task::test::TestOp as Actual;
#[noncopy]pub enum Inner{Held(Actual),Empty}
"#;
    let prefix = format!("\n{}\n", root.len()).len();
    let mut query = String::from(
        "let task_classes:SignatureResult=classify_task_layout(&mut types,&sigs);if task_classes.code!=0{return 50;}\n",
    );
    for (i, (name, flags)) in [
        ("OwnedOp", 3),
        ("OwnedPair", 3),
        ("OwnedWinner", 3),
        ("OwnedPool", 1),
        ("ImportedInner", 3),
        ("Outer", 3),
        ("PoolWrapped", 1),
    ]
    .into_iter()
    .enumerate()
    {
        let at = prefix + root.find(name).unwrap();
        query.push_str(&format!("let ty{i}:u64=type_lookup(&s,&types,0,{at},{});if ty{i}==0||type_owner_flags(&types,ty{i})!={flags}{{return {};}}\n",at+name.len(),60+i));
    }
    let at = prefix + root.rfind("TestOp").unwrap();
    query.push_str(&format!("let pure:u64=type_lookup(&s,&types,0,{at},{});if pure==0||type_owner_flags(&types,pure)!=1||type_task_obligation(&types,pure){{return 80;}}return 0;",at+"TestOp".len()));
    let source=DRIVER.replace("use bootstrap::signatures::collect;",
        "use bootstrap::signatures::collect;use bootstrap::signatures::classify_task_layout;use bootstrap::layout::type_owner_flags;use bootstrap::layout::type_task_obligation;")
        .replace("QUERY",&query);
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    registry.push(SourceModule {
        path: "bootstrap::signatures",
        source: include_str!("../../bootstrap/signatures.nk"),
    });
    let artifact = compile_with_modules(&source, &registry).unwrap();
    assert_eq!(
        run(
            &artifact,
            &[
                ("", root),
                ("inner", inner),
                (
                    "std::task::test",
                    include_str!("../../library/std/task/test.nk")
                )
            ]
        ),
        0
    );
}

#[test]
fn qualified_generic_callee_never_materializes_unrelated_free_function() {
    let root = "fn reserve<T>(x:T)->T{return x;} #[copy] struct M{x:u64} fn main()->u64{return M::reserve<u64>(42);}";
    let query = artifact("return callable_count(&sigs);");
    // Associated registry is not implemented yet. Preparation must retain
    // the source path and not instantiate the unrelated free declaration.
    assert_eq!(run(&query, &[("", root)]), 1);
    assert_eq!(
        run(
            &query,
            &[(
                "",
                "fn reserve<T>(x:T)->T{return x;}fn main()->u64{return reserve<u64>(42);}"
            )]
        ),
        2
    );
}

#[test]
fn concrete_generic_callsite_rows_keep_same_source_different_caller_instances_exact() {
    let root = r#"#[copy] struct Pair<A,B>{first:A,second:B}
    fn id<T>(x:T)->T{return x;} fn relay<T>(x:T)->T{return id<T>(x);}
    fn main()->u64{let a:Pair<u64,bool> = Pair{first:35,second:true};let b:Pair<bool,u64> = Pair{first:true,second:7};let x=relay<Pair<u64,bool>>(a);let y=relay<Pair<bool,u64>>(b);if x.second&&y.first{return x.first+y.second;}return 0;}"#;
    let query = artifact(
        r#"
if callable_count(&sigs)!=5{return 90;}
let mut row:u64=0;let mut maps:u64=0;let mut nested:u64=0;let mut first_source:u64=0;let mut first_end:u64=0;let mut first_caller:u64=0;let mut first_target:u64=0;let mut first_type:u64=0;
while row<record_count(&sigs){
    if record_field(&sigs,row,0)==3{
        maps=maps+1;
        let caller:u64=record_field(&sigs,row,1);let sym:u64=record_field(&sigs,row,2);let sa:u64=record_field(&sigs,row,3);let se:u64=record_field(&sigs,row,4);let target:u64=record_field(&sigs,row,5);
        if find_callsite(&sigs,caller,sym,sa,se)!=target||record_field(&sigs,target,0)!=1||record_field(&sigs,target,1)!=sym{return 91;}
        let env:u64=record_field(&sigs,target,6)>>9;
        if env==0||type_kind(&types,env)!=0{return 92;}
        if (record_field(&sigs,caller,6)&8)!=0{
            nested=nested+1;
            if nested==1{first_source=sa;first_end=se;first_caller=caller;first_target=target;first_type=record_field(&sigs,target,5);}
            else{if sa!=first_source||se!=first_end||caller==first_caller||target==first_target||record_field(&sigs,target,5)==first_type{return 93;}}
        }
    }
    row=row+1;
}
if maps!=4||nested!=2{return 94;}
return 42;
"#,
    );
    assert_eq!(run(&query, &[("", root)]), 42);
}

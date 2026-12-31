use natk_core::{
    STANDARD_MODULES, SourceModule, Value, compile, compile_with_modules,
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
use std::io::input::length;
use bootstrap::layout::LayoutResult;
use bootstrap::layout::collect_layouts;
use bootstrap::layout::type_lookup;
use bootstrap::layout::generic_template;
use bootstrap::layout::type_kind;
use bootstrap::layout::type_lanes;
use bootstrap::layout::lane_type;
use bootstrap::layout::type_noncopy;
use bootstrap::layout::type_owner_flags;
use bootstrap::layout::derive_task_obligations_full;
use bootstrap::layout::member_count;
use bootstrap::layout::member_lookup;
use bootstrap::layout::member_accessible;
use bootstrap::layout::member_public;
use bootstrap::layout::type_public;
use bootstrap::layout::member_at;
use bootstrap::layout::member_type;
use bootstrap::layout::member_ordinal;
use bootstrap::layout::member_offset;
use bootstrap::layout::ResolvedProductField;
use bootstrap::layout::resolve_product_field;
use bootstrap::parser::Parse;
use bootstrap::parser::expression;
use bootstrap::layout::try_success;
use bootstrap::layout::try_residual;
fn inspect(input:&Input,table:&Block,r:LayoutResult)->u64 {
    if r.code!=0{return r.code;}
    /* INSPECT */
    return 0;
}
fn settle(p:Provider)->u64 {match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn run(input:&Input,p:&Provider)->u64{
    match allocate(&p,1024){
        BlockResult::Ok(b)=>{let mut table:Block=b;let end:u64=length(&input);let result:LayoutResult=collect_layouts(&input,&mut table,0,0,end);let value:u64=inspect(&input,&table,result);close(table);return value;},
        BlockResult::Err(e)=>{return 990+e;},
    }
}
fn run_input(input:&Input)->u64{
    match open(){
        ProviderResult::Ok(p)=>{let result:u64=run(&input,&p);return result+settle(p);},
        ProviderResult::Err(e)=>{return 980+e;},
    }
}
fn main()->u64{
    match acquire(){
        Open::Ok(input)=>{let result:u64=run_input(&input);release(input);return result;},
        Open::Err(e)=>{return 970+e;},
    }
}
"#;

fn run(source: &str, inspect: &str) -> u64 {
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let driver = DRIVER.replace("/* INSPECT */", inspect);
    let art = compile_with_modules(&driver, &registry).unwrap();
    let result =
        execute_with_input_and_storage(&art, 100_000_000, source.as_bytes().to_vec(), 1024)
            .unwrap();
    match result {
        Value::U64(v) => v,
        other => panic!("{other:?}"),
    }
}
#[test]
fn nominal_layout_matches_stage0_types() {
    let source = "#[try(Yes, No)] enum Outcome {Yes(Point),No(u64)} #[copy] struct Point {x:u64,y:u64,z:u64} resource File; #[noncopy] enum Open {Ok(File),Err(u64)} enum Plain {A,B} fn main()->u64{return 0;}";
    compile(source).unwrap();
    let names = [
        "Outcome", "Point", "File", "Open", "Plain", "x", "z", "Yes", "No", "Ok", "Err",
    ];
    let mut inspect = String::new();
    for (i, name) in names.iter().enumerate() {
        let start = source.find(name).unwrap();
        inspect.push_str(&format!(
            "let a{i}:u64={start};let b{i}:u64={};",
            start + name.len()
        ));
    }
    inspect.push_str(r#"
    let outcome:u64=type_lookup(&input,&table,0,a0,b0);
    let point:u64=type_lookup(&input,&table,0,a1,b1);
    let file:u64=type_lookup(&input,&table,0,a2,b2);
    let open:u64=type_lookup(&input,&table,0,a3,b3);
    let plain:u64=type_lookup(&input,&table,0,a4,b4);
    if outcome==0||point==0||file==0||open==0||plain==0{return 101;}
    if type_kind(&table,outcome)!=4||type_kind(&table,point)!=3||type_kind(&table,file)!=2{return 102;}
    if type_lanes(&table,outcome)!=4||type_lanes(&table,point)!=3||type_lanes(&table,file)!=1||type_lanes(&table,plain)!=2{return 103;}
    if lane_type(&table,outcome,3)!=126||lane_type(&table,outcome,4)!=0{return 104;}
    if !type_noncopy(&table,open)||!type_noncopy(&table,file)||type_noncopy(&table,point)||type_noncopy(&table,outcome){return 105;}
    if member_count(&table,point)!=3||member_count(&table,outcome)!=2{return 106;}
    let x:u64=member_lookup(&input,&table,point,a5,b5);
    let z:u64=member_lookup(&input,&table,point,a6,b6);
    if member_type(&table,x)!=1||member_ordinal(&table,z)!=2||member_at(&table,point,2)!=z{return 107;}
    let yes:u64=member_lookup(&input,&table,outcome,a7,b7);
    let no:u64=member_lookup(&input,&table,outcome,a8,b8);
    let opened:u64=member_lookup(&input,&table,open,a9,b9);
    if member_type(&table,yes)!=point||member_type(&table,no)!=1||member_type(&table,opened)!=file{return 108;}
    if try_success(&table,outcome)!=0||try_residual(&table,outcome)!=1||try_success(&table,plain)!=18446744073709551615{return 109;}
    if type_lookup(&input,&table,7,a0,b0)!=0{return 110;}
    if type_lanes(&table,1)!=1||type_lanes(&table,2)!=1||type_lanes(&table,3)!=0||type_lanes(&table,4)!=3||lane_type(&table,2,0)!=127{return 111;}
    "#);
    assert_eq!(run(source, &inspect), 0);
}
#[test]
fn invalid_layouts_rejected() {
    for src in [
        "#[copy] struct P {x:str16}",
        "#[copy] struct P {x:u64,x:u64}",
        "#[copy] struct P {}",
        "resource X; #[copy] struct X {x:u64}",
        "resource u64;",
        "enum E {A,A}",
        "enum E {}",
        "enum E { A(bool) }",
        "resource R; #[copy] enum E {A(R)}",
        "#[copy] struct P{x:u64} #[noncopy] enum E {A(P)}",
        "#[try(A,A)] enum E {A,B}",
        "#[try(A,C)] enum E {A,B}",
        "#[try(A,A)] #[noncopy] enum E {A,B}",
        "#[copy] struct P {a:u64,b:u64,c:u64,d:u64,e:u64,f:u64,g:u64,h:u64,i:u64,j:u64,k:u64,l:u64,m:u64,n:u64,o:u64,p:u64} enum E {A(P)}",
        "enum E {A(Unknown)}",
    ] {
        let source = format!("{src} fn main()->u64{{return 0;}}");
        assert!(compile(&source).is_err(), "stage0 accepted {src}");
        assert_ne!(run(&source, ""), 0, "layout accepted {src}");
    }
}

#[test]
fn noncopy_try_layout_matches_stage0_and_bootstrap() {
    let source = "#[try(A,B)] #[noncopy] enum E {A,B} fn main()->u64{return 0;}";
    assert!(
        compile(source).is_ok(),
        "stage0 supports explicit nonCopy Try"
    );
    let start = source.find("E {").unwrap();
    let inspect = format!(
        r#"
        let t:u64=type_lookup(&input,&table,0,{start},{end});
        if t==0||!type_noncopy(&table,t)||type_lanes(&table,t)!=2{{return 101;}}
        if try_success(&table,t)!=0||try_residual(&table,t)!=1{{return 102;}}
        let a:u64=member_at(&table,t,0);let b:u64=member_at(&table,t,1);
        if member_type(&table,a)!=3||member_type(&table,b)!=3{{return 103;}}
    "#,
        end = start + 1
    );
    assert_eq!(
        run(source, &inspect),
        0,
        "bootstrap actual nonCopy Try layout"
    );
}

#[test]
fn actual_bootstrap_declarations_have_expected_lanes_and_visibility() {
    let lexer = include_str!("../../bootstrap/lexer.nk");
    let syntax = include_str!("../../bootstrap/syntax.nk");
    // Independent module layout tests; for the exact SyntaxNode declaration,
    // stop before Parsed, whose Span payload is imported from another scope.
    let source = format!("{lexer}\n{syntax}");
    let syntax_start = source.find("#[copy]\npub struct SyntaxNode").unwrap();
    let syntax_end = source.find("pub enum Parsed").unwrap();
    let mut inspect = format!(
        r#"
        let additional:LayoutResult=collect_layouts(&input,&mut table,1,{syntax_start},{syntax_end});
        if additional.code!=0{{return additional.code;}}
        "#
    );
    // Initial pass only scans lexer module; inject a second independent file range.
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let driver = DRIVER
        .replace("0,0,end)", &format!("0,0,{})", lexer.len()))
        .replace(
            "table:&Block,r:LayoutResult",
            "table:&mut Block,r:LayoutResult",
        )
        .replace(
            "inspect(&input,&table,result)",
            "inspect(&input,&mut table,result)",
        );
    for (i, (name, start)) in [
        ("Span", source.find("struct Span").unwrap() + 7),
        ("Token", source.find("enum Token").unwrap() + 5),
        ("SyntaxNode", syntax_start + "#[copy]\npub struct ".len()),
        ("start", source.find("pub start:u64").unwrap() + 4),
    ]
    .iter()
    .enumerate()
    {
        inspect.push_str(&format!(
            "let a{i}:u64={start};let b{i}:u64={};",
            start + name.len()
        ));
    }
    inspect.push_str(r#"
        let span:u64=type_lookup(&input,&table,0,a0,b0);
        let token:u64=type_lookup(&input,&table,0,a1,b1);
        let syntax:u64=type_lookup(&input,&table,1,a2,b2);
        if span==0||token==0||syntax==0{return 120;}
        if type_lanes(&table,span)!=2||type_lanes(&table,token)!=3||type_lanes(&table,syntax)!=10{return 121;}
        let error_variant:u64=member_at(&table,token,6);if member_count(&table,token)!=7||member_type(&table,error_variant)!=span{return 122;}
        let start:u64=member_lookup(&input,&table,span,a3,b3);
        if !type_public(&table,span)||!type_public(&table,syntax)||!member_public(&table,start){return 123;}
        if type_lookup(&input,&table,1,a0,b0)!=0{return 124;}
    "#);
    let driver = driver.replace("/* INSPECT */", &inspect);
    let art = compile_with_modules(&driver, &registry).unwrap();
    assert_eq!(
        execute_with_input_and_storage(&art, 100_000_000, source.into_bytes(), 1024).unwrap(),
        Value::U64(0)
    );
}

#[test]
fn imported_nominal_layouts_use_resolved_symbol_ids() {
    let root =
        "use one::Point as P; use two::Point as Q; enum Both {First(P),Second(Q)} fn main(){}";
    let one = "#[copy] pub struct Point{pub x:u64}";
    let two = "#[copy] pub struct Point{pub x:u64,pub y:u64}";
    let source = format!(
        "\n{}\n{root}\n@\none\n{}\n{one}\n@\ntwo\n{}\n{two}\n@\n",
        root.len(),
        one.len(),
        two.len()
    );
    let p = source.find("as P").unwrap() + 3;
    let q = source.find("as Q").unwrap() + 3;
    let both = source.find("Both").unwrap();
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let query = format!(
        r#"
      let a:u64=type_lookup(&input,&table,0,{p},{pend});
      let z:u64=type_lookup(&input,&table,0,{q},{qend});
      let both:u64=type_lookup(&input,&table,0,{both},{bothend});
      if a==0||z==0||both==0||a==z{{return 130;}}
      let first:u64=member_at(&table,both,0);
      let second:u64=member_at(&table,both,1);
      if member_type(&table,first)!=a||member_type(&table,second)!=z||type_lanes(&table,both)!=3{{return 131;}}
      let symbol:u64=lookup(&input,&symbols,0,{p},{pend});
      if type_for_symbol(&table,symbol)!=a{{return 132;}}
      return 0;
    "#,
        pend = p + 1,
        qend = q + 1,
        bothend = both + 4
    );
    let driver=DRIVER.replace("use std::io::input::length;","use std::io::input::length;use bootstrap::resolve::Resolution;use bootstrap::resolve::build;use bootstrap::resolve::lookup;use bootstrap::layout::collect_resolved_layouts;use bootstrap::layout::type_for_symbol;")
        .replace("table:&Block,r:LayoutResult","table:&Block,symbols:&Block,r:LayoutResult")
        .replace("/* INSPECT */",&query)
        .replace("return 0;\n}\nfn settle","}\nfn settle")
        .replace("let end:u64=length(&input);let result:LayoutResult=collect_layouts(&input,&mut table,0,0,end);let value:u64=inspect(&input,&table,result);close(table);return value;",r#"match allocate(&p,1024){BlockResult::Ok(x)=>{let mut symbols:Block=x;let r:Resolution=build(&input,&mut symbols);if r.code!=0{close(symbols);close(table);return r.code;}let result:LayoutResult=collect_resolved_layouts(&input,&symbols,&mut table);let got:u64=inspect(&input,&table,&symbols,result);close(symbols);close(table);return got;},BlockResult::Err(e)=>{close(table);return e;},}"#);
    let art = compile_with_modules(&driver, &registry).unwrap();
    assert_eq!(
        execute_with_input_and_storage(&art, 100_000_000, source.into_bytes(), 2048).unwrap(),
        Value::U64(0)
    );
}

#[test]
fn actual_bootstrap_module_bundle_collects_imported_enum_payloads() {
    let mut units = vec![("", "fn main(){}")];
    for m in MODULES {
        units.push((m.path, m.source));
    }
    // The current bootstrap compiler uses only explicit input, word storage,
    // publication and their ordinary types. Stdout's specialized async ABI
    // uses a separate source-validation path in stage0, and is not covered.
    for m in STANDARD_MODULES {
        if matches!(
            m.path,
            "std::io::input" | "alloc::words" | "alloc::publish" | "core::result"
        ) {
            units.push((m.path, m.source));
        }
    }
    let mut source = String::new();
    for (path, text) in units {
        source.push_str(&format!("{path}\n{}\n{text}\n@\n", text.len()));
    }
    let driver=DRIVER.replace("use std::io::input::length;","use std::io::input::length;use bootstrap::resolve::Resolution;use bootstrap::resolve::build;use bootstrap::layout::collect_resolved_layouts;")
        .replace("allocate(&p,1024)","allocate(&p,16384)")
        .replace("/* INSPECT */","")
        .replace("let end:u64=length(&input);let result:LayoutResult=collect_layouts(&input,&mut table,0,0,end);let value:u64=inspect(&input,&table,result);close(table);return value;",r#"match allocate(&p,16384){BlockResult::Ok(x)=>{let mut symbols:Block=x;let r:Resolution=build(&input,&mut symbols);if r.code!=0{close(symbols);close(table);return 100+r.code;}let result:LayoutResult=collect_resolved_layouts(&input,&symbols,&mut table);let got:u64=inspect(&input,&table,result);close(symbols);close(table);return got;},BlockResult::Err(e)=>{close(table);return e;},}"#);
    let mut registry = STANDARD_MODULES.to_vec();
    registry.extend_from_slice(MODULES);
    let art = compile_with_modules(&driver, &registry).unwrap();
    assert_eq!(
        execute_with_input_and_storage(&art, 2_000_000_000, source.into_bytes(), 32768).unwrap(),
        Value::U64(0)
    );
}

#[test]
fn attribute_argument_spelling_matches_stage0() {
    for source in [
        "#[copy()] struct P{x:u64} fn main(){}",
        "#[noncopy()] enum E{A} fn main(){}",
        "#[try(A,B,)] enum E{A,B} fn main(){}",
    ] {
        compile(source).unwrap();
        assert_eq!(run(source, ""), 0, "{source}");
    }
}

#[test]
fn direct_layout_headers_keep_opaque_resource_template_and_instance_distinct() {
    let source = "resource Handle<T>; #[noncopy] struct Node{value:u64,next:Handle<Node>}";
    let h = source.find("Handle").unwrap();
    let n = source.find("Node").unwrap();
    let next = source.find("next").unwrap();
    let inspect = format!(
        r#"
let h:u64=type_lookup(&input,&table,0,{h},{});
let template:u64=generic_template(&table,&input,0,{h},{});
let node:u64=type_lookup(&input,&table,0,{n},{});
if h!=0||template==0||node==0||type_lanes(&table,node)!=2||!type_noncopy(&table,node){{return 91;}}
let member:u64=member_lookup(&input,&table,node,{next},{});
let handle:u64=member_type(&table,member);
if handle==0||handle==template||type_kind(&table,handle)!=2||type_lanes(&table,handle)!=1||!type_noncopy(&table,handle)||member_count(&table,handle)!=0{{return 92;}}
return 42;
"#,
        h + 6,
        h + 6,
        n + 4,
        next + 4
    );
    assert_eq!(run(source, &inspect), 42);
    assert_eq!(run("resource Handle<T>;resource Handle;", ""), 3);
    assert_eq!(run("resource Handle;resource Handle<T>;", ""), 3);
}

#[test]
fn public_product_preserves_private_members_and_exact_source_scope() {
    let source = "#[copy]pub struct Mixed{hidden:u64,pub shown:bool}fn main()->u64{let v:Mixed=Mixed{hidden:42,shown:true};if v.shown{return v.hidden;}return 0;}";
    let artifact = compile(source).unwrap();
    assert_eq!(
        natk_core::execute(&artifact, 100_000).unwrap(),
        Value::U64(42)
    );
    let start = source.find("Mixed").unwrap();
    let inspect = format!(
        r#"
    let t:u64=type_lookup(&input,&table,0,{start},{end});
    if t==0||!type_public(&table,t)||type_lanes(&table,t)!=2{{return 101;}}
    let x:u64=member_at(&table,t,0);let y:u64=member_at(&table,t,1);
    if x==0||y==0||member_public(&table,x)||!member_public(&table,y){{return 102;}}
    if !member_accessible(&table,x,0)||member_accessible(&table,x,1)||!member_accessible(&table,y,1){{return 103;}}
    if member_accessible(&table,0,0)||member_accessible(&table,y,18446744073709551615){{return 104;}}
    "#,
        end = start + 5
    );
    assert_eq!(run(source, &inspect), 0);
}


#[test]
fn native_selector_identity_uses_actual_nominal_layout_and_source_scope() {
    let source = "#[copy]struct Pair{a:u64,b:u64}#[copy]struct Outer{before:Pair,pub value:bool}#[copy]struct Other{before:Pair,pub value:u64}fn main()->u64{return .value;}";
    let mut inspect = String::new();
    for (i,name) in ["Outer","Other","value","before"].iter().enumerate() {
        let start = source.find(name).unwrap();
        inspect.push_str(&format!("let a{i}:u64={start};let b{i}:u64={};",start+name.len()));
    }
    let selector_start=source.find(".value").unwrap();
    inspect.push_str(&format!("let selector_start:u64={selector_start};let selector_end:u64={};",selector_start+6));
    inspect.push_str(r#"
    let outer:u64=type_lookup(&input,&table,0,a0,b0);
    let other:u64=type_lookup(&input,&table,0,a1,b1);
    let mut field_start:u64=0;let mut field_end:u64=0;
    match expression(&input,selector_start,1,selector_end){
        Parse::Ok(selector)=>{if selector.kind!=29||selector.start!=selector_start||selector.end!=selector_end{return 100;}field_start=selector.right_start;field_end=selector.right_end;},
        Parse::Err(e)=>{return 104;},
    }
    let f:ResolvedProductField=resolve_product_field(&input,&table,outer,field_start,field_end,7);
    let g:ResolvedProductField=resolve_product_field(&input,&table,other,field_start,field_end,7);
    if f.code!=0||g.code!=0||f.owner!=outer||g.owner!=other||f.member==g.member||f.value!=2||g.value!=1{return 101;}
    if member_ordinal(&table,f.member)!=1||member_offset(&table,f.member)!=2||member_offset(&table,g.member)!=2{return 102;}
    let hidden:ResolvedProductField=resolve_product_field(&input,&table,outer,a3,b3,7);
    let local:ResolvedProductField=resolve_product_field(&input,&table,outer,a3,b3,0);
    let invalid:ResolvedProductField=resolve_product_field(&input,&table,1,a2,b2,0);
    if hidden.code!=6||hidden.member!=0||local.code!=0||local.owner!=outer||invalid.code!=5{return 103;}
    "#);
    assert_eq!(run(source,&inspect),0);
}


#[test]
fn nested_task_field_masks_follow_all_finalized_children_not_first_marked_child() {
    // Parent is deliberately declared before Child, so direct Task is
    // marked during the first task pass, while the nested bit needs another.
    let source = "resource Task;resource PairRole;resource WinnerRole;resource Plain;#[noncopy]struct Mixed{deep:Parent,other:Plain}#[noncopy]struct Parent{deep:Child,direct:Task}#[noncopy]struct Child{value:Task}fn main()->u64{return 0;}";
    let mut inspect=String::new();
    for (i,name) in ["Task","PairRole","WinnerRole","Parent","Child","Mixed"].iter().enumerate() {
        let start=source.find(name).unwrap();
        inspect.push_str(&format!("let a{i}:u64={start};let b{i}:u64={};",start+name.len()));
    }
    inspect.push_str(r#"
    let task:u64=type_lookup(&input,&table,0,a0,b0);
    let pair:u64=type_lookup(&input,&table,0,a1,b1);
    let winner:u64=type_lookup(&input,&table,0,a2,b2);
    let parent:u64=type_lookup(&input,&table,0,a3,b3);
    let child:u64=type_lookup(&input,&table,0,a4,b4);
    let mixed:u64=type_lookup(&input,&table,0,a5,b5);
    let status:LayoutResult=derive_task_obligations_full(&mut table,task,pair,winner,0,0);
    if status.code!=0{return 201+status.code;}
    let p:u64=type_owner_flags(&table,parent);
    let c:u64=type_owner_flags(&table,child);
    if p!=(3|(3<<8)|(3<<24)){return 101;}
    if c!=(3|(1<<8)|(1<<24)){return 102;}
    if type_owner_flags(&table,mixed)!=(3|(3<<8)|(1<<24)){return 103;}
    "#);
    let mut registry=STANDARD_MODULES.to_vec();registry.extend_from_slice(MODULES);
    // This actual layout test needs mutable authority over its caller-owned
    // compiler table; the ordinary read-only inspect helper is unchanged.
    let driver=DRIVER.replace("inspect(input:&Input,table:&Block,","inspect(input:&Input,table:&mut Block,")
        .replace("inspect(&input,&table,result)","inspect(&input,&mut table,result)")
        .replace("/* INSPECT */",&inspect);
    let art=compile_with_modules(&driver,&registry).unwrap();
    let result=execute_with_input_and_storage(&art,100_000_000,source.as_bytes().to_vec(),1024).unwrap();
    assert_eq!(result,Value::U64(0));
}

#[test]
fn owned_tuple_class_and_task_mask_derive_before_enclosing_enum_ready() {
    let source="resource Task;resource PairRole;resource WinnerRole;#[noncopy]enum Wrapped{Owned((Task,bool,Task)),Empty}fn main()->u64{return 0;}";
    let mut inspect=String::new();
    for (i,name) in ["Task","PairRole","WinnerRole","Wrapped","Owned"].iter().enumerate() {
        let start=source.find(name).unwrap();
        inspect.push_str(&format!("let a{i}:u64={start};let b{i}:u64={};",start+name.len()));
    }
    inspect.push_str(r#"
    let task:u64=type_lookup(&input,&table,0,a0,b0);
    let pair:u64=type_lookup(&input,&table,0,a1,b1);
    let winner:u64=type_lookup(&input,&table,0,a2,b2);
    let wrapper:u64=type_lookup(&input,&table,0,a3,b3);
    let owner:u64=member_lookup(&input,&table,wrapper,a4,b4);
    let tuple:u64=member_type(&table,owner);
    if type_kind(&table,tuple)!=3||!type_noncopy(&table,tuple)||type_lanes(&table,tuple)!=3||type_lanes(&table,wrapper)!=4{return 101;}
    if type_owner_flags(&table,tuple)!=(1|(5<<8)){return 103;}
    let status:LayoutResult=derive_task_obligations_full(&mut table,task,pair,winner,0,0);
    if status.code!=0{return 201+status.code;}
    if type_owner_flags(&table,tuple)!=(3|(5<<8)|(5<<24)){return 102;}
    return 0;
    "#);
    let mut registry=STANDARD_MODULES.to_vec();registry.extend_from_slice(MODULES);
    let driver=DRIVER.replace("inspect(input:&Input,table:&Block,","inspect(input:&Input,table:&mut Block,")
        .replace("inspect(&input,&table,result)","inspect(&input,&mut table,result)")
        .replace("/* INSPECT */",&inspect);
    let art=compile_with_modules(&driver,&registry).unwrap();
    let result=execute_with_input_and_storage(&art,100_000_000,source.as_bytes().to_vec(),1024).unwrap();
    assert_eq!(result,Value::U64(0));
}

#[test]
fn named_owned_payload_exact_offsets_and_mask_are_inferred_from_children(){
 let source="resource Task;resource PairRole;resource WinnerRole;#[noncopy]enum Wrapped{Owned{first:Task,stamp:bool,second:Task},Empty}fn main()->u64{return 0;}";
 let mut inspect=String::new();
 for (i,name) in ["Task","PairRole","WinnerRole","Wrapped","Owned"].iter().enumerate(){
  let start=source.find(name).unwrap();inspect.push_str(&format!("let a{i}:u64={start};let b{i}:u64={};",start+name.len()));
 }
 inspect.push_str(r#"
 let task:u64=type_lookup(&input,&table,0,a0,b0);
 let pair:u64=type_lookup(&input,&table,0,a1,b1);
 let winner:u64=type_lookup(&input,&table,0,a2,b2);
 let wrapper:u64=type_lookup(&input,&table,0,a3,b3);
 let member:u64=member_lookup(&input,&table,wrapper,a4,b4);
 let payload:u64=member_type(&table,member);
 if type_lookup(&input,&table,0,a4,b4)!=0{return 101;}
 if type_kind(&table,payload)!=3||!type_noncopy(&table,payload)||type_lanes(&table,payload)!=3||type_lanes(&table,wrapper)!=4{return 102;}
 if type_owner_flags(&table,payload)!=(1|(5<<8)){return 103;}
 let second:u64=member_at(&table,payload,2);if member_offset(&table,second)!=2{return 104;}
 let status:LayoutResult=derive_task_obligations_full(&mut table,task,pair,winner,0,0);
 if status.code!=0{return 201+status.code;}
 if type_owner_flags(&table,payload)!=(3|(5<<8)|(5<<24))||type_owner_flags(&table,wrapper)!=3{return 105;}
 return 0;
 "#);
 let mut registry=STANDARD_MODULES.to_vec();registry.extend_from_slice(MODULES);
 let driver=DRIVER.replace("inspect(input:&Input,table:&Block,","inspect(input:&Input,table:&mut Block,").replace("inspect(&input,&table,result)","inspect(&input,&mut table,result)").replace("/* INSPECT */",&inspect);
 let art=compile_with_modules(&driver,&registry).unwrap();
 let result=execute_with_input_and_storage(&art,100_000_000,source.as_bytes().to_vec(),1024).unwrap();
 assert_eq!(result,Value::U64(0));
}

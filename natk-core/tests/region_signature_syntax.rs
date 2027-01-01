// Actual source frontend: explicit named binder, elided region, ordinary
// type generics remain separate. Public physical representation is not
// authorized merely by successfully parsing the signature.
use natk_core::{parse, Item};

const EXPLICIT: &str = "struct Counter{value:u64} fn choose<'a>(a:Counter @ id<'a>,b:Counter @ id<'a>,left:bool)->Counter @ id<'a>{if left{return a;}return b;}";
const ELIDED: &str = "struct Counter{value:u64}fn same(x:Counter @ id)->Counter @ id{return x;}";
const MIXED: &str = "fn same<T,'a>(x:T @ id<'a>)->T @ id<'a>{return x;}";

#[test]
fn explicit_region_binder_and_identity_type_parse() {
    for source in [EXPLICIT, ELIDED, MIXED] {
        let m = parse(source).unwrap_or_else(|e| panic!("region signature syntax {source}: {e:?}"));
        assert!(m.items.iter().any(|i| matches!(i.value, Item::Function(_))));
    }
}

#[test]
fn explicit_regions_are_not_type_arguments_and_physical_gate_is_closed() {
    use natk_core::Type;
    for (source, type_binders, region_binders, named) in [
        (EXPLICIT, 0, 1, Some("a")),
        (ELIDED, 0, 0, None),
        (MIXED, 1, 1, Some("a")),
    ] {
        let m = parse(source).unwrap();
        let f = m
            .items
            .iter()
            .find_map(|i| match &i.value {
                Item::Function(f) => Some(f),
                _ => None,
            })
            .unwrap();
        assert_eq!(f.type_parameters.len(), type_binders);
        assert_eq!(f.region_parameters.len(), region_binders);
        for ty in std::iter::once(&f.parameters[0].value.ty).chain(f.result.iter()) {
            let Type::RegionId {
                logical,
                marker,
                region,
            } = &ty.value
            else {
                panic!("{ty:?}")
            };
            assert!(matches!(logical.value, Type::Named("Counter" | "T")));
            assert_eq!(marker.value, "id");
            assert_eq!(region.as_ref().map(|r| r.value), named);
            if let Some(r) = region {
                assert_eq!(&source[r.span.start..r.span.end], "'a");
            }
        }
        let full = format!("{source}fn main()->u64{{return 42;}}");
        let errors = natk_core::compile(&full)
            .err()
            .expect("unselected region representation must not emit Wasm");
        assert!(
            errors.iter().any(|e| e
                .message
                .contains("public representation and owner provenance")),
            "{errors:?}"
        );
    }
    let host = "extern fn bad(x:Counter @ id)->u64;fn main()->u64{return 42;}";
    assert!(parse(host).is_err(), "no new host ABI");
}

#[test]
fn malformed_region_type_or_binder_rejected_without_expression_association() {
    for source in [
        "fn f<'>(x:Counter @ id)->Counter @ id{return x;}",
        "fn f<'a>(x:Counter @ id<a>)->Counter @ id{return x;}",
        "fn f<'a>(x:Counter @ id<'a,'b>)->Counter @ id{return x;}",
        "fn f(x:Counter @ token)->Counter @ id{return x;}",
        "fn f(x:Counter @ id @ id)->Counter @ id{return x;}",
        "fn f(x:u64)->u64{return x @ token;}",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
    let m = parse("fn same<T>(x:T)->T{return x;}").unwrap();
    let Item::Function(f) = &m.items[0].value else {
        panic!()
    };
    assert_eq!(f.type_parameters.len(), 1);
    assert!(f.region_parameters.is_empty());
}

#[test]
fn unused_imported_region_signature_cannot_disappear_before_physical_gate() {
    let source = "use sample::unused;fn main()->u64{return 42;}";
    let registry = [natk_core::SourceModule {
        path: "sample",
        source: "pub fn unused<T,'a>(x:T @ id<'a>)->T @ id<'a>{return x;}",
    }];
    let error = natk_core::compile_with_modules(source, &registry)
        .err()
        .expect("unused imported template cannot erase region signature");
    assert!(
        error.iter().any(|d| d
            .message
            .contains("public representation and owner provenance")),
        "{error:?}"
    );
}

#[path = "support/native_graph_helper.rs"]
#[allow(dead_code)]
mod native;

#[test]
fn actual_native_region_syntax_is_not_physical_authority() {
    for source in [EXPLICIT, ELIDED, MIXED] {
        let full = format!("{source}fn main()->u64{{return 42;}}");
        for marker in ["@core-release", "@core-debug"] {
            let (status, out) = native::run_with_modules_profile(&full, &[], marker);
            let natk_core::Value::U64(code) = status else {
                panic!("{status:?}")
            };
            assert_eq!(code & 1023, 119, "{source} {marker}: {code}");
            assert!(out.is_none());
        }
    }
}

#[test]
fn signature_relation_rejects_ambiguous_elision_before_physical_gate() {
    let source="struct Counter{value:u64}fn bad(a:Counter @ id,b:Counter @ id)->Counter @ id{return a;}fn main()->u64{return 42;}";
    let errors = natk_core::compile(source).err().unwrap();
    assert!(
        errors
            .iter()
            .any(|d| d.message.contains("ambiguous output region")),
        "{errors:?}"
    );
}
#[test]
fn native_signature_relation_rejects_ambiguous_elision_before_physical_gate() {
    let source="struct Counter{value:u64}fn bad(a:Counter @ id,b:Counter @ id)->Counter @ id{return a;}fn main()->u64{return 42;}";
    let (status, out) = native::run_with_modules_profile(source, &[], "@core-release");
    let natk_core::Value::U64(code) = status else {
        panic!("{status:?}")
    };
    assert_eq!(code & 1023, 123, "{code}");
    assert!(out.is_none());
}

#[test]
fn wrong_region_return_is_rejected_by_actual_source_body_checker() {
    let source="struct Counter{value:u64}fn bad<'a,'b>(a:Counter @ id<'a>,b:Counter @ id<'b>)->Counter @ id<'a>{return b;}fn main()->u64{return 42;}";
    let errors = natk_core::compile(source).err().unwrap();
    assert!(
        errors
            .iter()
            .any(|d| d.message.contains("return region relation")),
        "{errors:?}"
    );
}
#[test]
fn native_wrong_region_return_is_rejected_by_actual_source_body_checker() {
    let source="struct Counter{value:u64}fn bad<'a,'b>(a:Counter @ id<'a>,b:Counter @ id<'b>)->Counter @ id<'a>{return b;}fn main()->u64{return 42;}";
    let (status, out) = native::run_with_modules_profile(source, &[], "@core-release");
    let natk_core::Value::U64(code) = status else {
        panic!("{status:?}")
    };
    assert_eq!(code & 1023, 126, "{code}");
    assert!(out.is_none());
}

fn check_relation(
    source: &str,
    entries: &[natk_core::SourceModule<'_>],
    expected: Option<(&str, u64)>,
) {
    let full = format!("{source}fn main()->u64{{return 42;}}");
    let editor = natk_core::check_editor(&full, entries);
    let errors = natk_core::compile_with_modules(&full, entries)
        .err()
        .expect("physical representation must remain unselected");
    match expected {
        Some((message, _)) => {
            assert!(editor.is_err(), "{source}");
            assert!(
                errors.iter().any(|e| e.message.contains(message)),
                "{source}: {errors:?}"
            );
        }
        None => {
            assert_eq!(
                editor.unwrap(),
                natk_core::EditorCheckCoverage::RegionSignatureOnly,
                "{source}"
            );
            assert!(
                errors.iter().any(|e| e
                    .message
                    .contains("public representation and owner provenance")),
                "{source}: {errors:?}"
            );
        }
    }
    for marker in ["@core-debug", "@core-release"] {
        let (status, out) = native::run_with_modules_profile(&full, entries, marker);
        let natk_core::Value::U64(code) = status else {
            panic!("{status:?}")
        };
        assert_eq!(
            code & 1023,
            expected.map_or(119, |(_, code)| code),
            "{source} {marker}: {code}"
        );
        assert!(out.is_none());
    }
}

#[test]
fn named_and_elided_relations_are_local_and_explicit() {
    let t = "struct Counter{value:u64}";
    for (definition, message, code) in [
        (
            "fn f<'a,'a>(x:Counter @ id<'a>)->Counter @ id<'a>{return x;}",
            "duplicate explicit region",
            120,
        ),
        (
            "fn f(x:Counter @ id<'a>)->Counter @ id{return x;}",
            "undeclared explicit region",
            121,
        ),
        (
            "fn f<'a>(x:Counter @ id<'a>)->Counter @ id<'b>{return x;}",
            "undeclared explicit region",
            121,
        ),
        (
            "fn f<'a,'b>(x:Counter @ id<'a>)->Counter @ id<'b>{return x;}",
            "return-only region",
            124,
        ),
        (
            "fn f<'a>(x:Counter @ id)->Counter @ id<'a>{return x;}",
            "return-only region",
            124,
        ),
        (
            "fn f(x:Counter @ id,y:Counter @ id)->Counter @ id{return x;}",
            "ambiguous output region",
            123,
        ),
        (
            "fn f(x:Missing @ id)->Missing @ id{return x;}",
            "unknown logical type",
            125,
        ),
    ] {
        check_relation(&format!("{t}{definition}"), &[], Some((message, code)));
    }
    for definition in [
        "fn f<'a>(x:Counter @ id<'a>,y:Counter @ id<'a>)->Counter @ id{return y;}",
        "fn f<'a,'b>(x:Counter @ id<'a>,y:Counter @ id<'b>)->Counter @ id<'b>{return y;}",
        "fn f<'a>(x:Counter @ id<'a>)->Counter @ id<'a>{let alias=x;return (alias);}",
        "fn f(x:Counter @ id)->Counter @ id{x}",
        "fn f<'a /* binder */ >(x:Counter @ id<'a>)->Counter @ id<'a>{return x;}",
        "fn f<'a>(x:Counter @ id<'a>)->Counter @ id<'a>{return x;}fn g<'a>(y:Counter @ id<'a>)->Counter @ id<'a>{return y;}",
    ]{
        check_relation(&format!("{t}{definition}"),&[],None);
    }
}

#[test]
fn region_body_calls_and_control_flow_use_real_input_relations() {
    let t = "struct Counter{value:u64}struct Other{value:u64}";
    let choose="fn choose<'r>(a:Counter @ id<'r>,b:Counter @ id<'r>,left:bool)->Counter @ id<'r>{if left{return a;}else{return b;}}";
    for definition in [
        "fn caller<'a>(x:Counter @ id<'a>,y:Counter @ id<'a>,flag:bool)->Counter @ id<'a>{let alias=choose(x,y,flag);return alias;}",
        "fn caller(x:Counter @ id)->Counter @ id{return choose(x,x,true);}",
        "fn caller<'a>(x:Counter @ id<'a>,flag:bool)->Counter @ id<'a>{if flag{let v=x;return v;}else if false{return x;}return x;}",
        "fn caller(x:Counter @ id,flag:bool)->Counter @ id{if flag{let alias=x;}return x;}",
    ]{check_relation(&format!("{t}{definition}{choose}"),&[],None);}
    for (definition,message,code) in [
        ("fn bad<'a,'b>(x:Counter @ id<'a>,y:Counter @ id<'b>)->Counter @ id<'a>{return choose(x,y,true);}","same input region",127),
        ("fn bad<'a>(x:Counter @ id<'a>,y:Other @ id<'a>)->Counter @ id<'a>{return y;}","return logical type",126),
        ("fn bad<'a>(x:Counter @ id<'a>,y:Other @ id<'a>)->Counter @ id<'a>{return choose(x,y,true);}","call logical type",127),
        ("fn bad<'a,'b>(x:Counter @ id<'a>,y:Counter @ id<'b>,flag:bool)->Counter @ id<'a>{if flag{return x;}return y;}","return region relation",126),
        ("fn bad(x:Counter @ id,flag:bool)->Counter @ id{if flag{return x;}}","every path",128),
        ("fn bad(x:Counter @ id)->Counter @ id{if x{return x;}return x;}","condition must be bool",129),
        ("fn bad(x:Counter @ id)->Counter @ id{let choose=x;return choose(x,x,true);}","not a region function",127),
        ("fn bad(x:Counter @ id)->Counter @ id{let mut local=x;return local;}","unsupported statement",129),
        ("fn bad(x:Counter @ id)->Counter @ id{if true{let alias=x;}return alias;}","unknown region value",129),
        ("fn bad(x:Counter @ id)->Counter @ id{return x.value;}","unsupported expression",129),
    ]{check_relation(&format!("{t}{definition}{choose}"),&[],Some((message,code)));}
}

#[test]
fn region_calls_resolve_imported_nominal_identity_not_spelling() {
    let entries=[
        natk_core::SourceModule{path:"sample",source:"pub struct Counter{value:u64}pub fn keep<'a>(x:Counter @ id<'a>)->Counter @ id<'a>{return x;}"},
        natk_core::SourceModule{path:"other",source:"pub struct Counter{value:u64}"},
    ];
    check_relation("use sample::Counter as C;use sample::keep;use other::Counter as D;fn forward<'a>(x:C @ id<'a>)->C @ id<'a>{return keep(x);}",&entries,None);
    check_relation("use sample::Counter as C;use sample::keep;use other::Counter as D;fn forward<'a>(x:D @ id<'a>)->C @ id<'a>{return keep(x);}",&entries,Some(("call logical type",127)));
}

#[test]
fn region_source_does_not_merge_duplicate_logical_declarations() {
    check_relation("struct Counter{value:u64}struct Counter{other:bool}fn same(x:Counter @ id)->Counter @ id{return x;}",&[],Some(("duplicate/reserved module-level name",117)));
}

#[test]
fn region_source_does_not_merge_duplicate_abstract_type_binders() {
    check_relation(
        "fn same<T,T,'a>(x:T @ id<'a>)->T @ id<'a>{return x;}",
        &[],
        Some(("duplicate/reserved logical type binder", 125)),
    );
}

#[test]
fn abstract_logical_type_is_not_a_same_spelled_nominal_declaration() {
    check_relation(
        "struct T{value:u64}fn keep(x:T @ id)->T @ id{return x;}fn bad<T,'a>(x:T @ id<'a>)->T @ id<'a>{return keep(x);}",
        &[],Some(("call logical type mismatch",127)),
    );
}

#[test]
fn imported_region_diagnostic_preserves_declaring_module_path() {
    let registry=[natk_core::SourceModule{path:"sample",source:
        "pub struct Counter{value:u64}pub fn bad<'a,'b>(x:Counter @ id<'a>,y:Counter @ id<'b>)->Counter @ id<'a>{return y;}"}];
    let source = "use sample::bad;fn main()->u64{return 42;}";
    let errors = natk_core::compile_with_modules(source, &registry)
        .err()
        .unwrap();
    assert!(
        errors.iter().any(|d| d.message.contains("module sample:")
            && d.message.contains("return region relation mismatch")),
        "{errors:?}"
    );
}

#[test]
fn manager_nominal_region_signature_and_fields_are_static_proof() {
    let types = "struct Store<'a>{size:u64}struct Node{value:u64}struct List<'a>{nodes:Store<'a>,head:Node @ id<'a>,tail:Node @ id<'a>}";
    let good = format!("{types}fn keep<'a>(x:List<'a>)->List<'a>{{return x;}}");
    check_relation(&good, &[], None);
    check_relation(types, &[], None);
    let linked = format!("{types}fn keep<'a>(x:Store<'a>,y:Node @ id<'a>)->Node @ id<'a>{{return y;}}fn forward<'a>(x:Store<'a>,y:Node @ id<'a>)->Node @ id<'a>{{return keep(x,y);}}");
    check_relation(&linked, &[], None);
    for (src, message, code) in [
        (format!("{types}fn bad<'a,'b>(x:List<'a>,y:List<'b>)->List<'a>{{return y;}}"),"return region relation",126),
        (format!("{types}fn bad<'a,'b>(x:Store<'a>,y:Node @ id<'b>)->Node @ id<'b>{{return keep(x,y);}}fn keep<'a>(x:Store<'a>,y:Node @ id<'a>)->Node @ id<'a>{{return y;}}"),"region call requires the same input region",127),
        ("struct Store<'a>{size:u64}struct List<'a>{nodes:Store<'b>}".to_owned(),"undeclared explicit region binder",121),
        ("struct Store<'a,'a>{size:u64}".to_owned(),"duplicate explicit region binder",120),
        ("struct Store<T,'a>{size:u64}".to_owned(),"unsupported nominal region declaration shape",125),
        ("struct Store<'a>{size:u64,size:u64}".to_owned(),"duplicate field in nominal region declaration",125),
        ("struct Node{value:u64}struct List<'a>{head:Node @ id}".to_owned(),"aggregate field needs an explicit region binder",125),
        ("struct Store<'a>{size:u64}struct List{nodes:Store<'a>}".to_owned(),"undeclared explicit region binder",121),
        ("struct Store{size:u64}fn bad<'a>(x:Store<'a>)->Store<'a>{return x;}".to_owned(),"nominal region application",125),
        ("struct Store<'a>{size:u64}fn bad<'a,'b>(x:Store<'a>)->Store<'b>{return x;}".to_owned(),"return-only region",124),
    ] {check_relation(&src, &[], Some((message,code)));}
}

#[test]
fn nominal_region_arguments_are_separate_from_type_arguments_in_ast() {
    use natk_core::Type;
    let src = "struct Store<'a>{size:u64}struct List<'a>{nodes:Store<'a>}fn keep<'a>(x:List<'a>)->List<'a>{return x;}";
    let m = parse(src).unwrap();
    let Item::Struct(s) = &m.items[1].value else { panic!("expected struct") };
    assert!(s.type_parameters.is_empty());
    assert_eq!(s.region_parameters[0].value,"a");
    let Type::RegionApplied { name, region } = &s.fields[0].value.ty.value else { panic!("expected separately kinded nominal region argument") };
    assert_eq!(name.value,"Store");
    assert_eq!(&src[region.span.start..region.span.end],"'a");
    assert!(parse("extern fn forbidden(x:Store<'a>)->u64;").is_err());
    assert!(parse("fn forbidden(){let x:Store<'a>=0;}").is_err());
}

#[test]
fn imported_nominal_region_type_identity_is_not_manager_name_or_layout() {
    let modules = [
        natk_core::SourceModule {path:"left",source:"pub struct Store<'a>{size:u64}"},
        natk_core::SourceModule {path:"right",source:"pub struct Store<'a>{size:u64}"},
    ];
    let imports="use left::Store as A;use right::Store as B;";
    check_relation(&format!("{imports}fn keep<'a>(x:A<'a>)->A<'a>{{return x;}}fn forward<'a>(x:A<'a>)->A<'a>{{return keep(x);}}"), &modules, None);
    check_relation(&format!("{imports}fn keep<'a>(x:A<'a>)->A<'a>{{return x;}}fn forward<'a>(x:B<'a>)->A<'a>{{return keep(x);}}"), &modules, Some(("region call logical type mismatch",127)));
}

#[test]
fn nested_manager_field_types_have_explicit_regions_and_checked_ordinary_arity() {
    let prefix = "enum Option<T>{None,Some(T)}struct Node{value:u64}";
    let list = "struct Store<'a>{size:u64}struct List<'a>{nodes:Store<'a>,head:Option<Node @ id<'a>>,tail:Option<(Node @ id<'a>,Option<Store<'a>>)>}";
    check_relation(&format!("{prefix}{list}fn keep<'a>(x:List<'a>)->List<'a>{{return x;}}"), &[], None);
    for (field, message, code) in [
        ("Option<Node @ id<'b>>", "undeclared explicit region binder", 121),
        ("Option<Node @ id>", "aggregate field needs an explicit region binder", 125),
        ("Option<Node @ id<'a>,u64>", "ordinary generic field arity", 125),
        ("Node<Node @ id<'a>>", "ordinary generic field arity", 125),
        ("Option<'a>", "nominal region application", 125),
        ("Option<(Node @ id<'a>,Node @ id<'b>)>", "undeclared explicit region binder", 121),
    ] {
        check_relation(&format!("{prefix}struct List<'a>{{head:{field}}}"), &[], Some((message,code)));
    }
    check_relation(&format!("{prefix}struct Bare{{head:Option<Node @ id<'a>>}}"), &[], Some(("undeclared explicit region binder",121)));
    check_relation(&format!("{prefix}fn keep<'a>(x:Option<Node @ id<'a>>)->Option<Node @ id<'a>>{{return x;}}"), &[], None);
    assert!(parse(&format!("{prefix}extern fn bad(x:Option<Node @ id<'a>>)->u64;")).is_err());
}

#[test]
fn nested_manager_fields_resolve_imported_container_arity_by_declaration() {
    let modules = [
        natk_core::SourceModule {path:"left",source:"pub enum Option<T>{None,Some(T)}"},
        natk_core::SourceModule {path:"right",source:"pub enum Option<T,U>{None,Some((T,U))}"},
    ];
    let prefix = "use left::Option as A;use right::Option as B;struct Node{value:u64}";
    check_relation(&format!("{prefix}struct List<'a>{{head:A<Node @ id<'a>>}}"), &modules, None);
    check_relation(&format!("{prefix}struct List<'a>{{head:B<Node @ id<'a>>}}"), &modules, Some(("ordinary generic field arity",125)));
}

#[test]
fn nested_field_proof_has_same_bounded_depth_as_native() {
    // The Native field checker checks at most 64 child edges. Editor proof
    // must not advertise validation beyond that bound on Rust either.
    let ty = format!("{}u64 @ id<'a>{}", "Option<".repeat(65), ">".repeat(65));
    let source = format!("enum Option<T>{{None,Some(T)}}struct List<'a>{{head:{ty}}}");
    check_relation(&source, &[], Some(("field type nesting exceeds source proof limit",125)));
}

#[test]
fn compound_region_function_facts_are_recursive_and_input_derived() {
    let prefix = "enum Option<T>{None,Some(T)}enum Other<T>{None,Some(T)}struct Node{value:u64}";
    let keep = "fn keep<'a,'b>(x:(Option<Node @ id<'a>>,Node @ id<'b>))->(Option<Node @ id<'a>>,Node @ id<'b>){return x;}";
    let forward = "fn forward<'x,'y>(x:(Option<Node @ id<'x>>,Node @ id<'y>))->(Option<Node @ id<'x>>,Node @ id<'y>){let alias=keep(x);return alias;}";
    check_relation(&format!("{prefix}{keep}{forward}"), &[], None);
    check_relation(&format!("{prefix}fn keep<'a>(x:(Option<Node @ id<'a>>,Node @ id<'a>))->(Option<Node @ id>,Node @ id){{return x;}}"), &[], None);
    check_relation(&format!("{prefix}fn keep<'a>(x:Option<Node @ id<'a>>)->Option<Node @ id>{{return x;}}"), &[], None);
    check_relation(&format!("{prefix}{keep}fn forward<'x>(x:(Option<Node @ id<'x>>,Node @ id<'x>))->(Option<Node @ id<'x>>,Node @ id<'x>){{return keep(x);}}"), &[], None);
    let repeated = "fn repeat<'a>(x:(Option<Node @ id<'a>>,Node @ id<'a>))->(Option<Node @ id<'a>>,Node @ id<'a>){return x;}";
    for (body, message, code) in [
        (format!("{keep}fn bad<'x,'y>(x:(Option<Node @ id<'x>>,Node @ id<'y>))->(Option<Node @ id<'y>>,Node @ id<'x>){{return keep(x);}}"),"return region relation",126),
        (format!("{repeated}fn bad<'x,'y>(x:(Option<Node @ id<'x>>,Node @ id<'y>))->(Option<Node @ id<'x>>,Node @ id<'y>){{return repeat(x);}}"),"same input region",127),
        ("fn bad<'a,'b>(x:(Option<Node @ id<'a>>,Node @ id<'b>))->(Option<Node @ id>,Node @ id<'b>){return x;}".into(),"ambiguous output region",123),
        ("fn bad<'a,'b>(x:Option<Node @ id<'a>>)->Option<Node @ id<'b>>{return x;}".into(),"return-only region",124),
        ("fn bad<'a>(x:Option<Node @ id<'b>>)->Option<Node @ id<'a>>{return x;}".into(),"undeclared explicit region binder",121),
        ("fn bad<'a>(x:Option<Node @ id<'a>>)->Other<Node @ id<'a>>{return x;}".into(),"return logical type",126),
        ("fn bad<'a>(x:Option<Node @ id<'a>,u64>)->Option<Node @ id<'a>>{return x;}".into(),"ordinary generic",125),
        ("fn bad<'a>(x:Option<Node @ id<'a>>)->(Node @ id<'a>,u64){return x;}".into(),"return logical type",126),
        ("fn bad<'a>(x:(Node @ id<'a>,Node))->(Node @ id<'a>,Node){return x;}".into(),"ordinary owner types",125),
    ] {check_relation(&format!("{prefix}{body}"), &[], Some((message, code)));}
}

#[test]
fn compound_signature_depth_limit_is_not_reported_as_proved() {
    let ty = format!("{}u64 @ id<'a>{}", "Option<".repeat(65), ">".repeat(65));
    let source = format!("enum Option<T>{{None,Some(T)}}fn keep<'a>(x:{ty})->u64 @ id<'a>{{return x;}}fn main()->u64{{return 42;}}");
    let errors = natk_core::check_editor(&source, &[]).expect_err("depth65 cannot be reported as proved");
    assert!(errors.iter().any(|d|d.message.contains("signature type nesting exceeds source proof limit")), "{errors:?}");
}

#[test]
fn compound_calls_scope_substitutions_and_linked_nominal_identity() {
    let prefix="enum Option<T>{None,Some(T)}struct Node{value:u64}";
    let pick="fn pick<'a,'b>(x:Option<Node @ id<'a>>,y:Option<Node @ id<'b>>)->Option<Node @ id<'b>>{return y;}";
    check_relation(&format!("{prefix}{pick}fn caller<'x,'y>(x:Option<Node @ id<'x>>,y:Option<Node @ id<'y>>)->Option<Node @ id<'x>>{{let v=pick(x,pick(y,x));if true{{return v;}}return pick(y,v);}}"), &[], None);
    check_relation(&format!("{prefix}{pick}fn caller<'x,'y>(x:Option<Node @ id<'x>>,y:Option<Node @ id<'y>>)->Option<Node @ id<'y>>{{return pick(x,pick(y,x));}}"), &[], Some(("return region relation",126)));
    let repeat="fn repeat<'a>(x:Option<Node @ id<'a>>,y:(Node @ id<'a>,u64))->Option<Node @ id<'a>>{return x;}";
    check_relation(&format!("{prefix}{repeat}fn bad<'a,'b>(x:Option<Node @ id<'a>>,y:(Node @ id<'b>,u64))->Option<Node @ id<'a>>{{return repeat(x,y);}}"),&[],Some(("same input region",127)));
    let modules=[
        natk_core::SourceModule{path:"left",source:"pub enum Option<T>{None,Some(T)}pub struct Node{value:u64}pub fn keep<'a>(x:Option<Node @ id<'a>>)->Option<Node @ id<'a>>{return x;}"},
        natk_core::SourceModule{path:"right",source:"pub enum Option<T>{None,Some(T)}pub struct Node{value:u64}"},
    ];
    let imports="use left::Option as A;use right::Option as B;use left::Node as N;use right::Node as M;use left::keep;";
    check_relation(&format!("{imports}fn forward<'a>(x:A<N @ id<'a>>)->A<N @ id<'a>>{{return keep(x);}}"),&modules,None);
    for ty in ["B<N @ id<'a>>","A<M @ id<'a>>"]{
        check_relation(&format!("{imports}fn bad<'a>(x:{ty})->A<N @ id<'a>>{{return keep(x);}}"),&modules,Some(("region call logical type mismatch",127)));
    }
}

#[test]
fn existential_result_is_separate_and_never_implies_owner_witness() {
    let types="struct Arena<'a>{size:u64}struct Ordinary{size:u64}";
    let source=format!("{types}fn new_arena()->exists<'r> Arena<'r>{{return 0;}}");
    let module=parse(&source).expect("explicit existential result parses");
    let Item::Function(f)=&module.items[2].value else {panic!("function")};
    assert!(f.region_parameters.is_empty());
    let binder=f.result_existential.as_ref().expect("separate explicit output binder");
    assert_eq!(&source[binder.span.start..binder.span.end],"exists<'r>");
    assert_eq!(binder.value.marker.value,"exists");
    assert_eq!(binder.value.regions[0].value,"r");
    assert_eq!(&source[binder.value.regions[0].span.start..binder.value.regions[0].span.end],"'r");
    assert!(matches!(&f.result.as_ref().unwrap().value,natk_core::Type::RegionApplied{name,region} if name.value=="Arena"&&region.value=="r"));
    // It remains a source-level result relation only, with no owner evidence.
    check_relation(&source,&[],Some(("existential result owner construction or packing",122)));
    for (src,message,code) in [
        ("fn pack<'a>(x:Arena<'a>)->exists<'r> Arena<'r>{return x;}","existential result owner construction or packing",122),
        ("fn fake_constructor()->exists<'a> Arena<'a>{return Arena{size:0};}","existential result owner construction or packing",122),
        ("fn bad<'a>(x:Arena<'a>)->exists<'a> Arena<'a>{return x;}","duplicate or captured existential region binder",120),
        ("fn bad()->exists<'a,'a> Arena<'a>{return 0;}","duplicate or captured existential region binder",120),
        ("fn bad()->exists<'a> u64{return 0;}","unused existential result region binder",125),
        ("fn bad()->exists<'a> Arena<'b>{return 0;}","undeclared explicit region binder",121),
        ("fn bad(x:Arena<'a>)->exists<'a> Arena<'a>{return x;}","undeclared explicit region binder",121),
        ("fn bad()->exists<'a> Ordinary<'a>{return 0;}","nominal region application",125),
        ("fn bad<'r>()->exists<'a> (Arena<'a>,Arena<'r>){return 0;}","return-only region",124),
        ("fn bad()->exists<'a> (Arena<'a>,u64 @ id){return 0;}","ambiguous output region",123),
        ("fn generic<a>()->exists<'a> Arena<'a>{return 0;}","existential result owner construction or packing",122),
    ] {check_relation(&format!("{types}{src}"),&[],Some((message,code)));}
    check_relation("struct exists<'a>{size:u64}fn keep<'a>(x:exists<'a>)->exists<'a>{return x;}",&[],None);
    for source in [
        "extern fn make()->exists<'a> Arena<'a>;",
        "fn bad(x:exists<'a> Arena<'a>)->u64{return 0;}",
        "struct Bad<'a>{value:exists<'a> Arena<'a>}",
        "fn bad()->exists<T> Arena<'a>{return 0;}",
        "fn bad()->exists<> Arena<'a>{return 0;}",
    ] {assert!(parse(source).is_err(),"{source}");}
}

#[test]
fn existential_nested_results_check_all_hidden_binders_and_imported_kinds() {
    let types="enum Option<T>{None,Some(T)}struct Arena<'a>{size:u64}struct Node{value:u64}";
    let good="fn new_pair()->exists<'x,'y> (Option<Arena<'x>>,Arena<'y>,Option<Node @ id<'x>>){return 0;}";
    check_relation(&format!("{types}{good}"),&[],Some(("existential result owner construction or packing",122)));
    check_relation(&format!("{types}fn bad()->exists<'x,'y> (Arena<'x>,Node @ id<'x>){{return 0;}}"),&[],Some(("unused existential result region binder",125)));
    let modules=[
        natk_core::SourceModule{path:"left",source:"pub struct Arena<'r>{size:u64}"},
        natk_core::SourceModule{path:"right",source:"pub struct Arena{size:u64}"},
    ];
    let imports="use left::Arena as A;use right::Arena as B;";
    check_relation(&format!("{imports}fn make()->exists<'r> A<'r>{{return 0;}}"),&modules,Some(("existential result owner construction or packing",122)));
    check_relation(&format!("{imports}fn make()->exists<'r> B<'r>{{return 0;}}"),&modules,Some(("nominal region application",125)));
}

#[test]
fn existential_canonical_open_is_a_source_only_owner_witness() {
    let modules=[natk_core::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")}];
    let imports="use alloc::typed::Memory;use alloc::typed::open;";
    let source=format!("{imports}struct Arena<'a>{{raw:Memory}}fn new_arena(budget:u64)->exists<'a> Arena<'a>{{return Arena{{raw:open(budget)}};}}");
    check_relation(&source,&modules,None);
}

#[test]
fn existential_owner_witness_is_exact_and_linear() {
    let modules=[natk_core::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")}];
    let imports="use alloc::typed::Memory as Domain;use alloc::typed::open as start;use alloc::typed::close;use alloc::typed::reserve;";
    let ty="struct Boxed<'a>{owner:Domain,size:u64}";
    for body in [
        "return Boxed{size:budget,owner:start( budget, )};",
        "let d=start(budget);return Boxed{owner:d,size:1};",
        "Boxed{owner:start(budget),size:budget}",
        "let d=start(budget);Boxed{owner:d,size:budget}",
    ] {
        check_relation(&format!("{imports}{ty}fn make(budget:u64)->exists<'a> Boxed<'a>{{{body}}}"),&modules,None);
    }
    for body in [
        "return Boxed{owner:0,size:budget};",
        "return Boxed{owner:start(true),size:budget};",
        "return Boxed{owner:start(budget),size:true};",
        "return Boxed{owner:start(budget),owner:start(budget)};",
        "return Boxed{owner:start(budget)};",
        "return Boxed{other:start(budget),size:budget};",
        "let d=start(budget);return Boxed{owner:start(budget),size:budget};",
        "let d=start(budget);let copy=d;return Boxed{owner:copy,size:budget};",
        "let d=start(budget);close(d);return Boxed{owner:d,size:budget};",
        "return Boxed{owner:close(start(budget)),size:budget};",
        "return Boxed{owner:reserve(start(budget)),size:budget};",
        "if true{return Boxed{owner:start(budget),size:budget};}return Boxed{owner:start(budget),size:budget};",
    ] {
        check_relation(&format!("{imports}{ty}fn make(budget:u64)->exists<'a> Boxed<'a>{{{body}}}"),&modules,Some(("existential result owner construction or packing",122)));
    }
    check_relation(&format!("{imports}struct Pair<'a>{{left:Domain,right:Domain}}fn make()->exists<'a> Pair<'a>{{let d=start(1);return Pair{{left:d,right:d}};}}"),&modules,Some(("existential result owner construction or packing",122)));
    check_relation(&format!("{imports}struct Pair<'a>{{left:Domain,right:Domain}}fn make()->exists<'a> Pair<'a>{{return Pair{{left:start(1),right:start(2)}};}}"),&modules,Some(("existential result owner construction or packing",122)));
    check_relation(&format!("{imports}{ty}fn make(start:u64)->exists<'a> Boxed<'a>{{return Boxed{{owner:start(1),size:1}};}}"),&modules,Some(("existential result owner construction or packing",122)));
    let fake=natk_core::SourceModule{path:"fake",source:"pub resource Memory;#[host(typed_domain_open)] pub extern fn open(budget:u64)->Memory;"};
    check_relation("use fake::Memory;use fake::open;struct Arena<'a>{raw:Memory}fn make()->exists<'a> Arena<'a>{return Arena{raw:open(1)};}",&[fake],Some(("existential result owner construction or packing",122)));
    let spoof=natk_core::SourceModule{path:"alloc::typed",source:fake.source};
    check_relation("use alloc::typed::Memory;use alloc::typed::open;struct Arena<'a>{raw:Memory}fn make()->exists<'a> Arena<'a>{return Arena{raw:open(1)};}",&[spoof],Some(("existential result owner construction or packing",114)));
    check_relation(&format!("{imports}{ty}struct Other<'a>{{owner:Domain,size:u64}}fn make()->exists<'a> Boxed<'a>{{return Other{{owner:start(1),size:1}};}}"),&modules,Some(("existential result owner construction or packing",122)));
    check_relation(&format!("{imports}{ty}fn make()->exists<'a> Boxed<'a>{{return Boxed{{owner:start(1),size:1}};}}fn caller<'a>(x:Boxed<'a>)->Boxed<'a>{{return make();}}"),&modules,Some(("call requires a checked region signature",127)));
    let wrong=natk_core::SourceModule{path:"other",source:"pub resource Memory;"};
    check_relation("use alloc::typed::open;use other::Memory;struct Arena<'a>{raw:Memory}fn make()->exists<'a> Arena<'a>{return Arena{raw:open(1)};}",&[modules[0],wrong],Some(("existential result owner construction or packing",122)));
}

#[test]
fn canonical_typed_contract_remains_private_without_region_source() {
    let entries=[natk_core::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")}];
    let src="use alloc::typed::open;fn main()->u64{return 42;}";
    assert!(natk_core::compile_with_modules(src,&entries).is_err());
    for marker in ["@core-debug","@core-release"] {
        let (status,out)=native::run_with_modules_profile(src,&entries,marker);
        assert!(matches!(status,natk_core::Value::U64(n) if n&1023==114));
        assert!(out.is_none());
    }
}

#[test]
fn imported_only_existential_owner_requires_root_region_context() {
    let producer="use alloc::typed::Memory;use alloc::typed::open;pub struct Arena<'a>{raw:Memory}pub fn make()->exists<'a> Arena<'a>{return Arena{raw:open(1)};}";
    let entries=[
        natk_core::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")},
        natk_core::SourceModule{path:"maker",source:producer},
    ];
    let source="use maker::make;fn main()->u64{return 42;}";
    assert!(natk_core::compile_with_modules(source,&entries).is_err());
    for marker in ["@core-release","@core-debug"] {
        let (status,out)=native::run_with_modules_profile(source,&entries,marker);
        assert!(matches!(status,natk_core::Value::U64(n) if n&1023==114));
        assert!(out.is_none());
    }
    let diagnostic=natk_core::check_editor(source,&entries).expect_err("imported-only owner requires explicit root region proof context");
    assert!(diagnostic.iter().any(|d|d.message.contains("typed owner source requires a region-bearing root function")),"{diagnostic:?}");
    // Root region signature context is explicit; the imported producer is
    // still checked and the entire result must not physically publish.
    check_relation("use maker::Arena;use maker::make;fn keep<'a>(x:Arena<'a>)->Arena<'a>{return x;}",&entries,None);
}

#[test]
fn existential_owner_repack_uses_existing_let_and_moves() {
    let entries=[natk_core::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")}];
    let source="use alloc::typed::Memory;use alloc::typed::open;struct Arena<'a>{raw:Memory}fn make(budget:u64)->exists<'a> Arena<'a>{return Arena{raw:open(budget)};}fn forward(budget:u64)->exists<'b> Arena<'b>{let arena=make(budget);let moved=arena;return moved;}";
    check_relation(source,&entries,None);
}

#[test]
fn existential_repack_rejects_unproved_producers_and_moves() {
    let entries=[natk_core::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")}];
    let prefix="use alloc::typed::Memory;use alloc::typed::open;struct Arena<'a>{raw:Memory}";
    let maker="fn make(budget:u64)->exists<'a> Arena<'a>{return Arena{raw:open(budget)};}";
    for body in [
        "return make(budget);","make(budget)",
        "let a=make(budget);return a;","let a=make(budget);let b=a;let c=b;c",
        "let a=make(budget);let b=a;return b;",
    ]{
        let wrapper=format!("fn forward(budget:u64)->exists<'r> Arena<'r>{{{body}}}");
        check_relation(&format!("{prefix}{maker}{wrapper}"),&entries,None);
        check_relation(&format!("{prefix}{wrapper}{maker}"),&entries,None);
    }
    for body in [
        "let a=make(budget);let b=a;return a;",
        "let a=make(budget);let b=make(budget);return b;",
        "let a=make(budget);return make(budget);",
        "let a=make(budget);return 0;",
        "let a=make(budget);let a=a;return a;",
        "let budget=make(budget);return budget;",
        "let mut a=make(budget);return a;",
        "let a=make(budget);if true{return a;}return a;",
        "let a=make(budget);while true{return a;}return a;",
        "return make(true);","return make();","return make(budget,budget);",
        "let make=make(budget);return make(budget);",
        "return forward(budget);",
    ]{
        check_relation(&format!("{prefix}{maker}fn forward(budget:u64)->exists<'r> Arena<'r>{{{body}}}"),&entries,Some(("existential result owner construction or packing",122)));
    }
    check_relation(&format!("{prefix}fn first()->exists<'r> Arena<'r>{{return second();}}fn second()->exists<'r> Arena<'r>{{return first();}}"),&entries,Some(("existential result owner construction or packing",122)));
    check_relation(&format!("{prefix}{maker}struct Other<'a>{{raw:Memory}}fn wrong()->exists<'r> Other<'r>{{return make(1);}}"),&entries,Some(("existential result owner construction or packing",122)));
    check_relation(&format!("{prefix}fn fake(budget:u64)->exists<'r> Arena<'r>{{return Arena{{raw:budget}};}}fn forward()->exists<'r> Arena<'r>{{return fake(1);}}"),&entries,Some(("existential result owner construction or packing",122)));
    // A scalar parameter with the same spelling as a producer is not a call.
    check_relation(&format!("{prefix}{maker}fn forward(make:u64)->exists<'r> Arena<'r>{{return make(1);}}"),&entries,Some(("existential result owner construction or packing",122)));
}

#[test]
fn existential_repack_preserves_linked_nominal_identity() {
    let typed=natk_core::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")};
    let producer="use alloc::typed::Memory;use alloc::typed::open;pub struct Arena<'a>{raw:Memory}pub fn make(budget:u64)->exists<'a> Arena<'a>{return Arena{raw:open(budget)};}";
    let entries=[typed,natk_core::SourceModule{path:"left",source:producer},natk_core::SourceModule{path:"right",source:producer}];
    let imports="use left::Arena as A;use left::make as create;use right::make as other;";
    check_relation(&format!("{imports}fn forward()->exists<'r> A<'r>{{let a=create(1);let b=a;return b;}}"),&entries,None);
    check_relation(&format!("{imports}fn forward()->exists<'r> A<'r>{{return other(1);}}"),&entries,Some(("existential result owner construction or packing",122)));
}

#[test]
fn existential_repack_has_bounded_acyclic_depth_and_statement_count() {
    let entries=[natk_core::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")}];
    let prefix="use alloc::typed::Memory;use alloc::typed::open;struct Arena<'a>{raw:Memory}";
    let maker="fn make()->exists<'a> Arena<'a>{return Arena{raw:open(1)};}";
    for depth in [32,33]{
        let mut source=prefix.to_string();
        for i in 0..depth {
            let target=if i+1==depth{"make".into()}else{format!("f{}",i+1)};
            source.push_str(&format!("fn f{i}()->exists<'r> Arena<'r>{{return {target}();}}"));
        }
        source.push_str(maker);
        check_relation(&source,&entries,if depth==32{None}else{Some(("existential result owner construction or packing",122))});
    }
    for count in [63,64]{
        let mut body="let a0=make();".to_string();
        for i in 1..count{body.push_str(&format!("let a{i}=a{};",i-1));}
        body.push_str(&format!("return a{};",count-1));
        check_relation(&format!("{prefix}{maker}fn forward()->exists<'r> Arena<'r>{{{body}}}"),&entries,if count==63{None}else{Some(("existential result owner construction or packing",122))});
    }
}

#[test]
fn native_typed_admission_guard_uses_symbol_rows_not_signature_rows() {
    for source in [
        include_str!("../../book/examples/method-dot.nk"),
        include_str!("../../book/examples/method-explicit.nk"),
        "struct Counter{value:u64}fn add(x:Counter,n:u64)->Counter{return Counter{value:x.value+n};}fn main()->u64{return add(Counter{value:40},2).value;}",
    ] {
        for marker in ["@core-debug","@core-release"] {
            let (status,out)=native::run_with_modules_profile(source,&[],marker);
            assert_eq!(status,natk_core::Value::U64(0),"{source} {marker}");
            let art=natk_core::load_bootstrap_artifact(out.expect("ordinary method/nominal output")).unwrap();
            natk_core::verify_memoryless(art.wasm()).unwrap();
            assert_eq!(natk_core::execute(&art,100_000).unwrap(),natk_core::Value::U64(42));
        }
    }
    let entries=[natk_core::SourceModule{path:"model",source:"pub fn answer()->u64{return 42;}"}];
    for marker in ["@core-debug","@core-release"] {
        let (status,out)=native::run_with_modules_profile("use model::answer;fn main()->u64{return answer();}",&entries,marker);
        assert_eq!(status,natk_core::Value::U64(0));
        let artifact=natk_core::load_bootstrap_artifact(out.unwrap()).unwrap();
        assert_eq!(natk_core::execute(&artifact,100_000).unwrap(),natk_core::Value::U64(42));
    }
}

const ORDINARY_OWNER_MAKER: &str="use alloc::typed::Memory;use alloc::typed::open;pub struct Arena<'a>{pub raw:Memory}pub fn make(budget:u64)->exists<'a> Arena<'a>{return Arena{raw:open(budget)};}";
const ORDINARY_OWNER_CLOSE: &str="use alloc::typed::Memory;use alloc::typed::close;use alloc::typed::Closing;fn finish(m:Memory)->u64{match close(m){Closing::Closed=>{return 0;},Closing::Busy(m)=>{return finish(m);},}}";
const ORDINARY_OWNER_MAIN: &str="fn main()->u64{let arena=make(4);match close(arena.raw){Closing::Closed=>{return 42;},Closing::Busy(m)=>{return finish(m);},}}";

fn check_ordinary_owner(source:&str,entries:&[natk_core::SourceModule<'_>],expected:Option<(&str,u64)>){
    let editor=natk_core::check_editor(source,entries);
    assert!(natk_core::compile_with_modules(source,entries).is_err(),"physical output must remain closed");
    if let Some((message,_))=expected{
        let errors=editor.expect_err("unproved ordinary owner cannot be source proof");
        assert!(errors.iter().any(|e|e.message.contains(message)),"{errors:?}");
    }else{assert_eq!(editor.unwrap(),natk_core::EditorCheckCoverage::RegionSignatureOnly);}
    for marker in ["@core-debug","@core-release"]{
        let (status,out)=native::run_with_modules_profile(source,entries,marker);
        assert!(matches!(status,natk_core::Value::U64(n) if n&1023==expected.map_or(119,|(_,c)|c)),"{source} {marker}: {status:?}");
        assert!(out.is_none());
    }

}

#[test]
fn ordinary_owner_disposition_requires_actual_close_and_allows_imported_producer(){
    let typed=natk_core::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")};
    let entries=[typed,natk_core::SourceModule{path:"maker",source:ORDINARY_OWNER_MAKER}];
    let import=format!("use maker::make;{ORDINARY_OWNER_CLOSE}");
    check_ordinary_owner(&format!("{import}{ORDINARY_OWNER_MAIN}"),&entries,None);
    let direct=ORDINARY_OWNER_MAKER.replace("use alloc::typed::Memory;","");
    check_ordinary_owner(&format!("{ORDINARY_OWNER_CLOSE}{direct}{ORDINARY_OWNER_MAIN}"),&[typed],None);
    check_ordinary_owner(&format!("{ORDINARY_OWNER_CLOSE}{direct}fn main()->u64{{let arena=make(4);return 42;}}"),&[typed],Some(("ordinary existential owner disposition",122)));
}

#[test]
fn ordinary_owner_rejects_unsettled_or_unproved_close_paths(){
    let typed=natk_core::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")};
    let entries=[typed];
    let prefix=format!("{ORDINARY_OWNER_CLOSE}{}",ORDINARY_OWNER_MAKER.replace("use alloc::typed::Memory;",""));
    let main=ORDINARY_OWNER_MAIN;
    let moved=main.replace("match close(arena.raw)","let moved=arena;match close(moved.raw)");
    check_ordinary_owner(&format!("{prefix}{moved}"),&entries,None);
    for (name,invalid) in [
        ("moved",main.replace("match close(arena.raw)","let moved=arena;match close(arena.raw)")),
        ("duplicate",main.replace("match close(arena.raw)","let moved=arena;let twice=arena;match close(moved.raw)")),
        ("second root",main.replace("match close(arena.raw)","let second=make(4);match close(arena.raw)")),
        ("wrong field",main.replace("arena.raw","arena.missing")),
        ("wrong role",main.replace("close(arena.raw)","fake(arena.raw)")),
        ("close twice",main.replace("match close(arena.raw)","let first=close(arena.raw);match close(arena.raw)")),
        ("busy discard",main.replace("return finish(m);","return 0;")),
        ("busy wrong arg",main.replace("finish(m)","finish(arena.raw)")),
        ("wrong enum",main.replace("Closing::","Other::")),
        ("closed scalar",main.replace("return 42;","return true;")),
        ("branch",main.replace("match close(arena.raw)","if true{return 42;}match close(arena.raw)")),
        ("unproved slot",main.replace("match close(arena.raw)","let pending=reserve(arena.raw);match close(arena.raw)")),
        ("nested dropped", "fn main()->u64{if true{let arena=make(4);}return 42;}".into()),
        ("nested argument", "fn main()->u64{return finish(make(4));}".into()),
    ] {
        // Keep the source fully linked even for unsupported operations.
        let mut extra=String::new();
        if name=="wrong role"{extra.push_str("fn fake(m:Memory)->Closing{return Closing::Busy(m);}");}
        if name=="wrong enum"{extra.push_str("enum Other{Closed,Busy(Memory)}");}
        if name=="unproved slot"{extra.push_str("use alloc::typed::reserve;");}
        check_ordinary_owner(&format!("{prefix}{extra}{invalid}"),&entries,Some(("ordinary existential owner disposition",122)));
    }
    // A source attribute with the same spelling is not trusted authority.
    let spoof=natk_core::SourceModule{path:"spoof",source:"use alloc::typed::Memory;use alloc::typed::Closing;#[host(typed_domain_close)] pub extern fn close(m:Memory)->Closing;"};
    let wrong=ORDINARY_OWNER_MAIN.replace("close(arena.raw)","fake_close(arena.raw)");
    check_ordinary_owner(&format!("use spoof::close as fake_close;{prefix}{wrong}"),&[typed,spoof],Some(("ordinary existential owner disposition",122)));
    let bad_helper=prefix.replace("return finish(m);","return 0;");
    check_ordinary_owner(&format!("{bad_helper}{main}"),&entries,Some(("ordinary existential owner disposition",122)));
    let imported_private=ORDINARY_OWNER_MAKER.replace("pub raw","raw");
    let modules=[typed,natk_core::SourceModule{path:"maker",source:&imported_private}];
    check_ordinary_owner(&format!("use maker::make;{ORDINARY_OWNER_CLOSE}{main}"),&modules,Some(("ordinary existential owner disposition",122)));
}

#[test]
fn ordinary_owner_lexical_discovery_and_exact_imported_aliases(){
    let typed=natk_core::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")};
    let entries=[typed,natk_core::SourceModule{path:"maker",source:ORDINARY_OWNER_MAKER}];
    let alias="use maker::make as acquire;use alloc::typed::Memory as Domain;use alloc::typed::close as dispose;use alloc::typed::Closing as End;fn settle(m:Domain)->u64{match dispose(m){End::Closed=>{return 0;},End::Busy(m)=>{return settle(m);},}}fn main()->u64{let a=acquire(4);let b=a;match dispose(b.raw){End::Closed=>{return 42;},End::Busy(m)=>{return settle(m);},}}";
    check_ordinary_owner(alias,&entries,None);
    for body in [
        "return 42;",
        "let make=42;return make;",
        "if true{let make=42;return make;}return 42;",
        "let make=42;let v=(make,1);return make;",
        "let value=Choice::Some(42);let x=match value{Choice::Some(make)=>make,Choice::None=>0};return x;",
    ]{
        let source=format!("use maker::make;enum Choice{{None,Some(u64)}}fn main()->u64{{{body}}}");
        check_ordinary_owner(&source,&entries,Some(("typed owner source requires",114)));
    }
    // An actual package reference in a nested expression cannot silently pass.
    let source=format!("use maker::make;fn main()->u64{{let x=(make(1),42);return 42;}}");
    check_ordinary_owner(&source,&entries,Some(("ordinary existential owner disposition",122)));
}

#[test]
fn ordinary_owner_linear_transfer_preserves_brand() {
    let typed=natk_core::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")};
    let pass="pub fn pass<'a>(a:Arena<'a>)->Arena<'a>{let b=a;return b;}";
    let main=ORDINARY_OWNER_MAIN.replace("match close(arena.raw)","let next=pass(arena);match close(next.raw)");
    let prefix=format!("{ORDINARY_OWNER_CLOSE}{}",ORDINARY_OWNER_MAKER.replace("use alloc::typed::Memory;",""));
    check_ordinary_owner(&format!("{prefix}{pass}{main}"),&[typed],None);
    let module=format!("{ORDINARY_OWNER_MAKER}{pass}");
    let modules=[typed,natk_core::SourceModule{path:"maker",source:&module}];
    check_ordinary_owner(&format!("use maker::make;use maker::pass;{ORDINARY_OWNER_CLOSE}{main}"),&modules,None);
    for invalid in [
        main.replace("close(next.raw)","close(arena.raw)"),
        main.replace("match close(next.raw)","let again=pass(arena);match close(next.raw)"),
        main.replace("match close(next.raw){Closing::Closed=>{return 42;},Closing::Busy(m)=>{return finish(m);},}","return 42;"),
        main.replace("let next=pass(arena);","let pass=arena;let next=pass(arena);"),
    ]{
        check_ordinary_owner(&format!("{prefix}{pass}{invalid}"),&[typed],Some(("ordinary existential owner disposition",122)));
    }
    let other=format!("{ORDINARY_OWNER_MAKER}{pass}");
    let wrong_modules=[typed,natk_core::SourceModule{path:"maker",source:&module},natk_core::SourceModule{path:"other",source:&other}];
    check_ordinary_owner(&format!("use maker::make;use other::pass;{ORDINARY_OWNER_CLOSE}{main}"),&wrong_modules,Some(("ordinary existential owner disposition",122)));
    let branch=pass.replace("let b=a;return b;","if true{return a;}return a;");
    check_ordinary_owner(&format!("{prefix}{branch}{main}"),&[typed],Some(("ordinary existential owner disposition",122)));
    let comma=pass.replace("a:Arena<'a>)","a:Arena<'a>,)");
    check_ordinary_owner(&format!("{prefix}{comma}{main}"),&[typed],None);
    let tail=pass.replace("let b=a;return b;","let b=a;b");
    check_ordinary_owner(&format!("{prefix}{tail}{main}"),&[typed],None);
    let repack="fn forward()->exists<'r> Arena<'r>{let a=make(4);return pass(a);}";
    check_relation(&format!("{prefix}{pass}{repack}"),&[typed],None);
    let duplicate=pass.replace("return b;","return a;");
    check_ordinary_owner(&format!("{prefix}{duplicate}{main}"),&[typed],Some(("ordinary existential owner disposition",122)));
}

#[test]
fn ordinary_owner_conditional_disposal(){
    let typed=natk_core::SourceModule{path:"alloc::typed",source:include_str!("../../library/alloc/typed.nk")};
    let dispose="pub fn dispose<'a>(a:Arena<'a>)->u64{match close(a.raw){Closing::Closed=>{return 42;},Closing::Busy(m)=>{return finish(m);},}}";
    let main="fn main()->u64{let a=make(4);return dispose(a);}";
    let prefix=format!("{ORDINARY_OWNER_CLOSE}{}",ORDINARY_OWNER_MAKER.replace("use alloc::typed::Memory;",""));
    check_ordinary_owner(&format!("{prefix}{dispose}{main}"),&[typed],None);
    let module=format!("{prefix}{dispose}");
    let entries=[typed,natk_core::SourceModule{path:"maker",source:&module}];
    check_ordinary_owner("use maker::make;use maker::dispose;fn main()->u64{let a=make(4);dispose(a)}",&entries,None);
    let other=[typed,natk_core::SourceModule{path:"maker",source:&module},natk_core::SourceModule{path:"other",source:&module}];
    check_ordinary_owner("use maker::make;use other::dispose;fn main()->u64{let a=make(4);return dispose(a);}",&other,Some(("ordinary existential owner disposition",122)));
    let pass="fn pass<'a>(a:Arena<'a>)->Arena<'a>{let b=a;return b;}";
    check_ordinary_owner(&format!("{prefix}{dispose}{pass}fn main()->u64{{let a=make(4);let b=pass(a);return dispose(b);}}"),&[typed],None);
    for body in [
        "let a=make(4);let b=a;return dispose(a);",
        "let a=make(4);let b=make(4);return dispose(a);",
        "let a=make(4);return 42;",
        "return dispose(42);",
        "let a=make(4);let n=dispose(a);return n;",
    ]{
        check_ordinary_owner(&format!("{prefix}{dispose}fn main()->u64{{{body}}}"),&[typed],Some(("ordinary existential owner disposition",122)));
    }
    for bad in [dispose.replace("a.raw","a.missing"),dispose.replace("return finish(m);","return 0;"),dispose.replace("close(a.raw)","fake(a.raw)") ]{
        let extra="fn fake(m:Memory)->Closing{return Closing::Busy(m);}";
        check_ordinary_owner(&format!("{prefix}{extra}{bad}{main}"),&[typed],Some(("ordinary existential owner disposition",122)));
    }
    check_ordinary_owner(&format!("{prefix}{dispose}fn main()->u64{{return 42;}}"),&[typed],Some(("conditional owner disposition",122)));
    check_ordinary_owner(&format!("{prefix}{dispose}{main}fn alias<'a>(a:Arena<'a>)->u64{{return dispose(a);}}"),&[typed],Some(("call requires a checked region signature",127)));
    // The owning module can hide the raw field; a different module cannot
    // manufacture the same authority by spelling the linked nominal.
    let hidden=module.replace("pub raw","raw");
    let hidden_entries=[typed,natk_core::SourceModule{path:"maker",source:&hidden}];
    check_ordinary_owner("use maker::make;use maker::dispose;fn main()->u64{let a=make(4);return dispose(a);}",&hidden_entries,None);
    let foreign=format!("use maker::Arena;{ORDINARY_OWNER_CLOSE}{dispose}");
    let hidden_maker=ORDINARY_OWNER_MAKER.replace("pub raw","raw");
    let hidden_entries=[typed,natk_core::SourceModule{path:"maker",source:&hidden_maker},natk_core::SourceModule{path:"other",source:&foreign}];
    check_ordinary_owner("use maker::make;use other::dispose;fn main()->u64{let a=make(4);return dispose(a);}",&hidden_entries,Some(("ordinary existential owner disposition",122)));

}

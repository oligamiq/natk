// Actual source frontend: explicit named binder, elided region, ordinary
// type generics remain separate. Public physical representation is not
// authorized merely by successfully parsing the signature.
use natk_core::{Item, parse};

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

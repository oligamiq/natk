#[path = "support/generic_impl_cases.rs"]
mod cases;
#[path = "support/native_graph_helper.rs"]
#[allow(dead_code)]
mod native;
use natk_core::{SourceModule, Value};

#[test]
fn native_concrete_generic_impl_owner_self_and_method_arguments_are_separate() {
    for (source, modules) in [
        (cases::positive(), vec![]),
        (
            cases::imported(),
            vec![SourceModule {
                path: "model",
                source: cases::DECL,
            }],
        ),
    ] {
        for profile in ["@core-debug", "@core-release"] {
            let (status, bytes) = native::run_with_modules_profile(&source, &modules, profile);
            assert_eq!(status, Value::U64(0), "{source}");
            let art = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
            natk_core::verify_memoryless(art.wasm()).unwrap();
            assert_eq!(natk_core::execute(&art, 100_000).unwrap(), Value::U64(42));
        }
    }
}
#[test]
fn native_generic_impl_rejects_invalid_declarations_dispatch_and_unregistered_bounds() {
    for source in cases::BAD_DECLS {
        let (status, bytes) = native::run_with_modules(source, &[]);
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none());
    }
    for body in cases::BAD_BODIES {
        let source = format!("{}{}{}", cases::DECL, cases::CALLERS, body);
        let (status, bytes) = native::run_with_modules(&source, &[]);
        assert_ne!(status, Value::U64(0), "{source}");
        assert!(bytes.is_none());
    }
    let modules = [SourceModule {
        path: "model",
        source: cases::DECL,
    }];
    let (status, bytes) = native::run_with_modules(cases::FOREIGN_PRIVATE, &modules);
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}

#[test]
fn native_generic_enum_and_opaque_resource_owner_methods_preserve_actual_identity() {
    for source in [cases::GENERIC_ENUM, cases::GENERIC_RESOURCE] {
        let (status, bytes) = native::run_with_modules(source, &[]);
        assert_eq!(status, Value::U64(0), "{source}");
        let a = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
        natk_core::verify_memoryless(a.wasm()).unwrap();
        assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
    }
    let wrong = cases::GENERIC_RESOURCE.replace(
        "forward(x:Token<u64>)->Token<u64>",
        "forward(x:Token<u64>)->Token<bool>",
    );
    let (status, bytes) = native::run_with_modules(&wrong, &[]);
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}
#[test]
fn native_unknown_impl_bound_cannot_be_ignored() {
    let (status, bytes) = native::run_with_modules(cases::UNREGISTERED_BOUND, &[]);
    let Value::U64(status) = status else {
        panic!("status must be u64")
    };
    assert_eq!(
        status & 1023,
        117,
        "actual semantic resolver unsupported bound status"
    );
    assert!(bytes.is_none());
}

#[test]
fn native_same_spelled_generic_owners_and_private_generic_method_use_exact_declarations() {
    let (status, bytes) =
        native::run_with_modules(cases::SAME_NAMED_ROOT, &cases::same_named_registry());
    assert_eq!(status, Value::U64(0));
    let a = natk_core::load_bootstrap_artifact(bytes.unwrap()).unwrap();
    assert_eq!(natk_core::execute(&a, 100_000).unwrap(), Value::U64(42));
    let modules = [SourceModule {
        path: "model",
        source: cases::DECL,
    }];
    let (status, bytes) = native::run_with_modules(cases::FOREIGN_GENERIC_PRIVATE, &modules);
    assert_ne!(status, Value::U64(0));
    assert!(bytes.is_none());
}

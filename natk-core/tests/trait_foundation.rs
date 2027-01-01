use natk_core::{
    BuildProfile, SourceModule, Value, compile, compile_with_modules_and_profile, execute,
    verify_memoryless,
};

const CONCRETE: &str = include_str!("fixtures/trait-foundation/concrete.nk");
const OTHER: &str = include_str!("fixtures/trait-foundation/concrete-other.nk");

#[test]
fn concrete_trait_methods_execute_actual_bodies() {
    for (source, expected) in [(CONCRETE, 42), (OTHER, 13)] {
        for profile in [BuildProfile::Debug, BuildProfile::Release] {
            let artifact = compile_with_modules_and_profile(source, &[], profile)
                .unwrap_or_else(|errors| panic!("{errors:?}"));
            verify_memoryless(artifact.wasm()).unwrap();
            assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(expected));
        }
    }
}

#[test]
fn concrete_trait_contracts_reject_invalid_unused_and_ambiguous_impls() {
    for (source, phrase) in [
        (
            include_str!("fixtures/trait-foundation/missing.nk"),
            "missing trait method",
        ),
        (
            include_str!("fixtures/trait-foundation/extra.nk"),
            "extra trait method",
        ),
        (
            include_str!("fixtures/trait-foundation/signature-mismatch.nk"),
            "trait method signature mismatch",
        ),
        (
            include_str!("fixtures/trait-foundation/duplicate-impl.nk"),
            "duplicate trait implementation",
        ),
        (
            include_str!("fixtures/trait-foundation/ambiguous-direct.nk"),
            "ambiguous associated member",
        ),
    ] {
        let errors = compile(source).unwrap_err();
        assert!(
            errors.iter().any(|error| error.message.contains(phrase)),
            "{phrase}: {errors:?}"
        );
    }
    assert!(compile(include_str!("fixtures/trait-foundation/no-impl.nk")).is_err());
}

#[test]
fn imported_trait_identity_is_resolved_not_spelling() {
    let modules = [SourceModule {
        path: "model",
        source: "pub trait Value { fn value(x: Self)->u64; }",
    }];
    let source = "use model::Value as Contract; #[copy] struct Counter{count:u64} impl Contract for Counter{fn value(x:Self)->u64{return x.count;}}fn main()->u64 {let c=Counter{count:42};return Counter::value(c);}";
    let artifact =
        compile_with_modules_and_profile(source, &modules, BuildProfile::Release).unwrap();
    assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(42));
}

#[test]
fn inline_bound_selects_exact_trait_and_owner_without_runtime_dispatch() {
    for source in [
        include_str!("fixtures/trait-foundation/bounded.nk"),
        include_str!("fixtures/trait-foundation/bound-directed.nk"),
        include_str!("fixtures/trait-foundation/bound-marker.nk"),
        include_str!("fixtures/trait-foundation/bound-nested.nk"),
        include_str!("fixtures/trait-foundation/bound-owner.nk"),
    ] {
        for profile in [BuildProfile::Debug, BuildProfile::Release] {
            let artifact = compile_with_modules_and_profile(source, &[], profile)
                .unwrap_or_else(|errors| panic!("{source}: {errors:?}"));
            verify_memoryless(artifact.wasm()).unwrap();
            assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(42));
        }
    }
}
#[test]
fn inline_bound_fails_closed_even_for_unused_marker_or_member() {
    for (source, phrase) in [
        (
            include_str!("fixtures/trait-foundation/bound-not-structural.nk"),
            "concrete type does not implement required trait",
        ),
        (
            include_str!("fixtures/trait-foundation/bound-marker-missing.nk"),
            "concrete type does not implement required trait",
        ),
        (
            include_str!("fixtures/trait-foundation/bound-unknown-unused.nk"),
            "unknown trait bound",
        ),
        (
            include_str!("fixtures/trait-foundation/bound-missing-member.nk"),
            "member is not in required trait",
        ),
    ] {
        let err = compile(source).unwrap_err();
        assert!(
            err.iter().any(|e| e.message.contains(phrase)),
            "{phrase}: {err:?}"
        );
    }
}
#[test]
fn inline_bound_uses_imported_trait_identity_and_exact_evidence() {
    let modules = [
        SourceModule {
            path: "one",
            source: "pub trait Value{fn value(x:Self)->u64;}",
        },
        SourceModule {
            path: "two",
            source: "pub trait Value{fn value(x:Self)->u64;}",
        },
    ];
    let source = "use one::Value as A;use two::Value as B;#[copy]struct Counter{count:u64}impl A for Counter{fn value(x:Self)->u64{return x.count;}}fn read<T:A>(x:T)->u64{return T::value(x);}fn main()->u64{let c=Counter{count:42};return read<Counter>(c);}";
    let artifact =
        compile_with_modules_and_profile(source, &modules, BuildProfile::Release).unwrap();
    assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(42));
    let wrong = source.replace("read<T:A>", "read<T:B>");
    assert!(
        compile_with_modules_and_profile(&wrong, &modules, BuildProfile::Release)
            .unwrap_err()
            .iter()
            .any(|e| e
                .message
                .contains("concrete type does not implement required trait"))
    );
}

#[test]
fn owner_identity_and_all_unused_implementation_bodies_are_checked() {
    let valid = "trait Relay { fn relay(x:Self)->Self; } #[noncopy] enum Owner{Value(u64)} impl Relay for Owner{fn relay(x:Self)->Self{return x;}} fn main()->u64{let x=Owner::Value(42);let y=Owner::relay(x);match y{Owner::Value(v)=>{return v;},}}";
    let artifact = compile(valid).unwrap();
    assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(42));
    let wrong = "trait Relay{fn relay(x:Self)->Self;}#[noncopy]enum Owner{Value(u64)}#[noncopy]enum Different{Value(u64)}impl Relay for Owner{fn relay(x:Self)->Different{return Different::Value(42);}}fn main()->u64{return 42;}";
    assert!(
        compile(wrong)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("trait method signature mismatch"))
    );
    let unused = "trait Value{fn value(x:Self)->u64;}#[copy]struct Counter{count:u64}impl Value for Counter{fn value(x:Self)->u64{return false;}}fn main()->u64{return 42;}";
    assert!(compile(unused).is_err());
}

#[test]
fn unqualified_trait_impl_does_not_leak_into_old_implicit_generic_dispatch() {
    let source = "trait Value{fn value(x:Self)->u64;}#[copy]struct Counter{count:u64}impl Value for Counter{fn value(x:Self)->u64{return x.count;}}fn read<T>(x:T)->u64{return T::value(x);}fn main()->u64{let c=Counter{count:42};return read<Counter>(c);}";
    assert!(compile(source).is_err());
}

#[test]
fn concrete_selection_respects_trait_and_inherent_visibility() {
    let modules = [SourceModule {
        path: "model",
        source: "pub trait Value{fn value(x:Self)->u64;} #[copy] pub struct Counter{pub count:u64} impl Value for Counter{fn value(x:Self)->u64{return x.count;}} impl Counter{fn value(x:Self)->u64{return x.count+9;}}",
    }];
    let source = "use model::Value;use model::Counter;fn main()->u64{let c=Counter{count:42};return Counter::value(c);}";
    let artifact =
        compile_with_modules_and_profile(source, &modules, BuildProfile::Release).unwrap();
    assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(42));
    let without_trait =
        "use model::Counter;fn main()->u64{let c=Counter{count:42};return Counter::value(c);}";
    assert!(
        compile_with_modules_and_profile(without_trait, &modules, BuildProfile::Release)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("private"))
    );
    let private = [SourceModule {
        path: "model",
        source: "trait Value{fn value(x:Self)->u64;}#[copy]pub struct Counter{pub count:u64}impl Value for Counter{fn value(x:Self)->u64{return x.count;}}",
    }];
    assert!(
        compile_with_modules_and_profile(source, &private, BuildProfile::Release)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("private"))
    );
    assert!(
        compile_with_modules_and_profile(without_trait, &private, BuildProfile::Release).is_err()
    );
}
#[test]
fn linked_source_trait_coherence_uses_exact_imported_declarations() {
    let model = "pub trait Value{fn value(x:Self)->u64;}#[copy]pub struct Counter{pub count:u64}impl Value for Counter{fn value(x:Self)->u64{return x.count;}}";
    let modules = [SourceModule {
        path: "model",
        source: model,
    }];
    let source = "use model::Value;use model::Value as Alias;use model::Counter;fn main()->u64{let c=Counter{count:42};return Counter::value(c);}";
    let artifact =
        compile_with_modules_and_profile(source, &modules, BuildProfile::Release).unwrap();
    assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(42));
    let duplicate =
        format!("{model} impl Value for Counter{{fn value(x:Self)->u64{{return x.count+1;}}}}");
    let dup = [SourceModule {
        path: "model",
        source: &duplicate,
    }];
    assert!(
        compile_with_modules_and_profile(source, &dup, BuildProfile::Release)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("duplicate trait implementation"))
    );
    let foreign = "use model::Value;use model::Counter;impl Value for Counter{fn value(x:Self)->u64{return x.count;}}fn main()->u64{return 42;}";
    assert!(
        compile_with_modules_and_profile(foreign, &modules, BuildProfile::Release)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("same-module nominal owner"))
    );
    let same = [
        SourceModule {
            path: "one",
            source: model,
        },
        SourceModule {
            path: "two",
            source: model,
        },
    ];
    let root = "use one::Value as V1;use two::Value as V2;use one::Counter as C1;use two::Counter as C2;fn main()->u64{let x=C1{count:40};let y=C2{count:2};return C1::value(x)+C2::value(y);}";
    let artifact = compile_with_modules_and_profile(root, &same, BuildProfile::Release).unwrap();
    assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(42));
}

#[test]
fn inline_bound_declared_only_on_supported_function_parameters() {
    for src in [
        "trait A{} fn f<T:A,T:A>(x:T)->u64{return 42;}fn main()->u64{return 42;}",
        "trait A{} fn f<T:u64>(x:T)->u64{return 42;}fn main()->u64{return 42;}",
        "trait A{} fn f<T:A+A>(x:T)->u64{return 42;}fn main()->u64{return 42;}",
        "trait A{} struct Box<T:A>{value:T}fn main()->u64{return 42;}",
        "trait A{} #[copy]struct X{v:u64}impl X{fn f<T:A>(x:T)->u64{return 42;}}fn main()->u64{return 42;}",
        "trait A{} fn f<'a,T:A>(x:T)->u64{return 42;}fn main()->u64{return 42;}",
        "trait A{} fn f<T:A>(x:T)->u64 where T:A{return 42;}fn main()->u64{return 42;}",
    ] {
        assert!(compile(src).is_err(), "{src}");
    }
}

#[test]
fn distinct_bound_parameters_do_not_leak_across_template_instances() {
    let source = "trait First{fn value(x:Self)->u64;}trait Second{fn value(x:Self)->u64;}#[copy]struct Number{v:u64}impl First for Number{fn value(x:Self)->u64{return x.v;}}impl Second for Number{fn value(x:Self)->u64{return x.v+2;}}fn first<T:First>(x:T)->u64{return T::value(x);}fn both<A:First,B:Second>(x:A,y:B)->u64{return first<A>(x)+B::value(y);}fn main()->u64{let x=Number{v:20};return both<Number,Number>(x,x);}";
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let artifact = compile_with_modules_and_profile(source, &[], profile).unwrap();
        verify_memoryless(artifact.wasm()).unwrap();
        assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(42));
    }
}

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

const WHERE_BOUNDED:&str=include_str!("fixtures/trait-foundation/where-bounded.nk");
#[test]
fn where_bounds_normalize_and_execute_exact_static_contracts(){
    let directed=include_str!("fixtures/trait-foundation/bound-directed.nk")
        .replace("read<T: Value>(x:T)->u64","read<T>(x:T)->u64 where T:Value");
    let marker=include_str!("fixtures/trait-foundation/bound-marker.nk")
        .replace("consume<E:Error>(e:E)->u64","consume<E>(e:E)->u64 where E:Error");
    let nested=include_str!("fixtures/trait-foundation/bound-nested.nk")
        .replace("read<T:Value>(x:T)->u64","read<T>(x:T)->u64 where T:Value")
        .replace("relay<U:Value>(x:U)->u64","relay<U>(x:U)->u64 where U:Value");
    let owner=include_str!("fixtures/trait-foundation/bound-owner.nk")
        .replace("forward<T:Relay>(x:T)->T","forward<T>(x:T)->T where T:Relay");
    let multiple="trait First{fn value(x:Self)->u64;}trait Second{fn value(x:Self)->u64;}#[copy]struct Number{v:u64}impl First for Number{fn value(x:Self)->u64{return x.v;}}impl Second for Number{fn value(x:Self)->u64{return x.v+2;}}fn both<A,B>(x:A,y:B)->u64 where A:First,B:Second{return A::value(x)+B::value(y);}fn main()->u64{let x=Number{v:20};return both<Number,Number>(x,x);}";
    let mixed=multiple.replace("both<A,B>(x:A,y:B)->u64 where A:First,B:Second","both<A:First,B>(x:A,y:B)->u64 where B:Second");
    let no_result="trait Marker{}#[copy]struct Counter{count:u64}impl Marker for Counter{}fn consume<T>(x:T) where T:Marker{return;}fn main()->u64{let c=Counter{count:42};consume<Counter>(c);return c.count;}";
    for source in [WHERE_BOUNDED,&directed,&marker,&nested,&owner,multiple,&mixed,no_result]{
        for profile in [BuildProfile::Debug,BuildProfile::Release]{
            let artifact=compile_with_modules_and_profile(source,&[],profile).unwrap_or_else(|e|panic!("{source}: {e:?}"));
            verify_memoryless(artifact.wasm()).unwrap();
            assert_eq!(execute(&artifact,100_000).unwrap(),Value::U64(42));
        }
    }
    let parsed=natk_core::parse(WHERE_BOUNDED).unwrap();
    let f=parsed.items.iter().find_map(|i|match &i.value{natk_core::Item::Function(f) if f.name.value=="read"=>Some(f),_=>None}).unwrap();
    assert_eq!(f.type_parameters.len(),1);
    assert_eq!(f.type_bounds.len(),1);
    assert_eq!(f.type_bounds[0].value.parameter.value,"T");
    assert_eq!(f.type_bounds[0].value.contract.value,"Value");
    assert_ne!(f.type_bounds[0].value.parameter.span,f.type_parameters[0].span);
    for profile in [BuildProfile::Debug,BuildProfile::Release]{
        let inline=compile_with_modules_and_profile(include_str!("fixtures/trait-foundation/bounded.nk"),&[],profile).unwrap();
        let deferred=compile_with_modules_and_profile(WHERE_BOUNDED,&[],profile).unwrap();
        assert_eq!(inline.wasm(),deferred.wasm(),"where spelling must not change actual core output");
    }
}

#[test]
fn where_bounds_reject_unproved_duplicate_and_unsupported_contracts(){
    for (source,phrase) in [
        ("trait A{}fn f<T>(x:T)->u64 where Missing:A{return 42;}fn main()->u64{return 42;}","duplicate or undeclared trait-bound parameter"),
        ("trait A{}fn f<T:A>(x:T)->u64 where T:A{return 42;}fn main()->u64{return 42;}","duplicate or undeclared trait-bound parameter"),
        ("trait A{}fn f<T>(x:T)->u64 where T:A,T:A{return 42;}fn main()->u64{return 42;}","duplicate or undeclared trait-bound parameter"),
        ("fn f<T>(x:T)->u64 where T:Missing{return 42;}fn main()->u64{return 42;}","unknown trait bound"),
        ("trait A{}#[copy]struct X{v:u64}impl X{fn f<T>(x:T)->u64 where T:A{return 42;}}fn main()->u64{return 42;}","associated method trait bounds not established"),
        ("trait A{}fn f<'a,T>(x:T)->u64 where T:A{return 42;}fn main()->u64{return 42;}","trait bounds for async or region signature not established"),
    ]{
        let errors=compile(source).unwrap_err();assert!(errors.iter().any(|e|e.message.contains(phrase)),"{source}: {errors:?}");
    }
    for source in [
        "trait A{}trait B{}fn f<T>(x:T)->u64 where T:A+B{return 42;}fn main()->u64{return 42;}",
        "trait A{}fn f<T>(x:T)->u64 where T:A,{return 42;}fn main()->u64{return 42;}",
        "trait A{}struct Box<T> where T:A{value:T}fn main()->u64{return 42;}",
        "trait A{}extern fn f<T>(x:T)->u64 where T:A;fn main()->u64{return 42;}",
    ]{assert!(compile(source).is_err(),"{source}");}
    let missing=include_str!("fixtures/trait-foundation/bound-marker-missing.nk").replace("consume<E:Error>(e:E)->u64","consume<E>(e:E)->u64 where E:Error");
    assert!(compile(&missing).unwrap_err().iter().any(|e|e.message.contains("concrete type does not implement required trait")));
}

#[test]
fn where_bounds_resolve_imported_alias_and_preserve_contextual_identifier(){
    let modules=[
        SourceModule{path:"one",source:"pub trait Value{fn value(x:Self)->u64;}"},
        SourceModule{path:"two",source:"pub trait Value{fn value(x:Self)->u64;}"},
    ];
    let source="use one::Value as A;use two::Value as B;#[copy]struct Counter{count:u64}impl A for Counter{fn value(x:Self)->u64{return x.count;}}fn read<T>(x:T)->u64 where T:A{return T::value(x);}fn main()->u64{let c=Counter{count:42};return read<Counter>(c);}";
    for profile in [BuildProfile::Debug,BuildProfile::Release]{
        let artifact=compile_with_modules_and_profile(source,&modules,profile).unwrap();verify_memoryless(artifact.wasm()).unwrap();assert_eq!(execute(&artifact,100_000).unwrap(),Value::U64(42));
        let wrong=source.replace("where T:A","where T:B");
        assert!(compile_with_modules_and_profile(&wrong,&modules,profile).unwrap_err().iter().any(|e|e.message.contains("concrete type does not implement required trait")));
    }
    let ordinary=compile("fn where(x:u64)->u64{return x;}fn main()->u64{return where(42);}").unwrap();
    assert_eq!(execute(&ordinary,100_000).unwrap(),Value::U64(42));
    let private=[SourceModule{path:"model",source:"trait Hidden{}"}];
    let source="use model::Hidden;fn f<T>(x:T)->u64 where T:Hidden{return 42;}fn main()->u64{return 42;}";
    assert!(compile_with_modules_and_profile(source,&private,BuildProfile::Release).unwrap_err().iter().any(|e|e.message.contains("private")));
}

#[test]
fn associated_item_is_a_concrete_static_signature_contract() {
    let source = include_str!("fixtures/trait-foundation/associated-item.nk");
    for profile in [BuildProfile::Debug, BuildProfile::Release] {
        let artifact = compile_with_modules_and_profile(source, &[], profile)
            .unwrap_or_else(|errors| panic!("{errors:?}"));
        verify_memoryless(artifact.wasm()).unwrap();
        assert_eq!(execute(&artifact, 100_000).unwrap(), Value::U64(42));
    }
}

#[test]
fn associated_item_rejects_missing_extra_duplicate_and_unresolved_even_unused() {
    let source=include_str!("fixtures/trait-foundation/associated-item.nk");
    for (src,phrase) in [
        (source.replace("type Item = u64;", ""),"missing associated type Item"),
        (source.replace("type Item = u64;", "type Item = u64;type Extra=bool;"),"extra associated type definition"),
        (source.replace("type Item = u64;", "type Item = u64;type Item=u64;"),"duplicate associated type definition"),
        (source.replace("type Item;", "type Item;type Item;"),"duplicate associated type declaration"),
        (source.replace("type Item = u64;", "type Item = Missing;"),"unknown trait signature type"),
        (source.replace("Self::Item", "Self::Missing"),"unknown associated type projection"),
        (source.replace("Self::Item", "Counter::Item"),"trait signature projection requires Self"),
        (source.replace("type Item = u64;", "type Item = bool;"),"trait method signature mismatch"),
        ("trait Marker{type Item;}#[copy]struct Counter{count:u64}impl Marker for Counter{}fn main()->u64{return 42;}".into(),"missing associated type Item"),
        ("trait Marker{type Item;}#[copy]struct Counter{count:u64}impl Marker for Counter{type Item=Missing;}fn main()->u64{return 42;}".into(),"unknown trait signature type"),
    ] {
        let err=compile(&src).unwrap_err();
        assert!(err.iter().any(|e|e.message.contains(phrase)),"{phrase}: {err:?}");
    }
    for src in [
        source.replace("type Item = u64;","type Item=Self::Item;"),
        source.replace("type Item = u64;","type Item=Self::Other;type Other=Self::Item;"),
        source.replace("impl Select for Counter", "impl Counter"),
        source.replace("fn main() -> u64", "fn main() -> Counter::Item"),
        source.replace("fn select(x: Self) -> u64", "fn select(x: Self) -> Self::Item"),
        "trait A{type Item=u64;}fn main()->u64{return 42;}".into(),
        "trait A{type Item<T>;}fn main()->u64{return 42;}".into(),
        "trait A{type Item;}fn f<T:A>(x:T)->T::Missing{return x;}fn main()->u64{return 42;}".into(),
    ] { assert!(compile(&src).is_err(),"{src}"); }
}

#[test]
fn associated_item_preserves_nominal_alias_identity_and_noncopy_result() {
    let modules=[
        SourceModule{path:"api",source:"pub trait Select{fn select(x:Self)->Self::Item;type Item;}"},
        SourceModule{path:"model",source:"#[noncopy]pub enum Payload{Value(u64)}#[noncopy]pub enum Other{Value(u64)}"},
    ];
    let source="use api::Select as Contract;use model::Payload as Exact;use model::Payload as Alias;use model::Other;#[noncopy]enum Owner{Value(Exact)}impl Contract for Owner{fn select(x:Self)->Alias{match x{Owner::Value(v)=>{return v;},}}type Item=Exact;}fn main()->u64{let x=Owner::Value(Exact::Value(42));let y=Owner::select(x);match y{Exact::Value(v)=>{return v;},}}";
    for profile in [BuildProfile::Debug,BuildProfile::Release] {
        let artifact=compile_with_modules_and_profile(source,&modules,profile).unwrap();
        verify_memoryless(artifact.wasm()).unwrap();
        assert_eq!(execute(&artifact,100_000).unwrap(),Value::U64(42));
        let wrong=source.replace("type Item=Exact;","type Item=Other;");
        let err=compile_with_modules_and_profile(&wrong,&modules,profile).unwrap_err();
        assert!(err.iter().any(|e|e.message.contains("trait method signature mismatch")),"{err:?}");
    }
    let marker="trait Marker{type Item;}#[copy]struct Counter{count:u64}impl Marker for Counter{type Item=Self;}fn main()->u64{return 42;}";
    assert_eq!(execute(&compile(marker).unwrap(),100_000).unwrap(),Value::U64(42));
}

#[test]
fn associated_item_structural_projection_supports_nested_tuple_signature() {
    let source="trait Select{type Item;fn pair(x:Self,y:Self::Item)->(Self::Item,u64);}#[copy]struct Counter{count:u64}impl Select for Counter{type Item=u64;fn pair(x:Self,y:u64)->(u64,u64){return(x.count,y);}}fn main()->u64{let x=Counter{count:40};let(a,b)=Counter::pair(x,2);return a+b;}";
    for profile in [BuildProfile::Debug,BuildProfile::Release] {
        let artifact=compile_with_modules_and_profile(source,&[],profile).unwrap();
        verify_memoryless(artifact.wasm()).unwrap();
        assert_eq!(execute(&artifact,100_000).unwrap(),Value::U64(42));
    }
}

#[test]
fn bounded_associated_projection_is_lowered_before_layout() {
    let source=include_str!("fixtures/trait-foundation/associated-projection.nk");
    for profile in [BuildProfile::Debug,BuildProfile::Release] {
        let artifact=compile_with_modules_and_profile(source,&[],profile).unwrap();
        verify_memoryless(artifact.wasm()).unwrap();
        assert_eq!(execute(&artifact,100_000).unwrap(),Value::U64(42));
    }
}

#[test]
fn bounded_projection_checks_unused_declarations_and_exact_trait_evidence() {
    let source=include_str!("fixtures/trait-foundation/associated-projection.nk");
    for (src,phrase) in [
        (source.replace("T::Item", "T::Missing"),"associated type is not in required trait"),
        (source.replace("read<T: Select>","read<T>"),"associated type projection requires an explicit trait-bound parameter"),
        (source.replace("T::Item", "Counter::Item"),"associated type projection requires an explicit trait-bound parameter"),
        (source.replace("impl Select for Counter", "impl Counter").replace("type Item = u64;", ""),"concrete type does not implement required trait"),
        ("fn unused<T>(x:T)->T::Item{return x;}fn main()->u64{return 42;}".into(),"associated type projection requires an explicit trait-bound parameter"),
        ("trait A{type Item;}fn unused<T:A>(x:T)->T::Missing{return x;}fn main()->u64{return 42;}".into(),"associated type is not in required trait"),
        ("struct A<T>{field:T::Item}fn main()->u64{return 42;}".into(),"associated type projection requires an explicit trait-bound parameter"),
        ("trait A{type Item;}trait B{type Other;}fn unused<T:A>(x:T)->T::Other{return x;}fn main()->u64{return 42;}".into(),"associated type is not in required trait"),
    ] {
        let err=compile(&src).unwrap_err();
        assert!(err.iter().any(|e|e.message.contains(phrase)),"{phrase}: {err:?}");
    }
    let wrong_body=source.replace("return T::select(x);", "return false;");
    assert!(compile(&wrong_body).is_err());
    for src in [
        source.replace("read<T: Select>","read<T: Select+Select>"),
        source.replace("x: T) -> T::Item", "x: T @ id) -> T::Item"),
        source.replace("x: T) -> T::Item", "x: T) -> T::Item @ id"),
        source.replace("return T::select(x);", "let y:T::Item=T::select(x);return y;"),
    ] {assert!(compile(&src).is_err(),"{src}");}
}

#[test]
fn bounded_projection_keeps_exact_trait_alias_noncopy_and_nested_forwarding() {
    let modules=[
        SourceModule{path:"left",source:"pub trait Select{type Item;fn select(x:Self)->Self::Item;}"},
        SourceModule{path:"right",source:"pub trait Select{type Item;fn select(x:Self)->Self::Item;}"},
        SourceModule{path:"model",source:"#[noncopy]pub enum Payload{Value(u64)}#[noncopy]pub enum Other{Value(u64)}"},
    ];
    let source="use left::Select as A;use right::Select as B;use model::Payload as Exact;use model::Other as Different;#[noncopy]enum Owner{Value(Exact)}impl A for Owner{type Item=Exact;fn select(x:Self)->Exact{match x{Owner::Value(v)=>{return v;},}}}impl B for Owner{type Item=Different;fn select(x:Self)->Different{match x{Owner::Value(v)=>{match v{Exact::Value(n)=>{return Different::Value(n+2);},}},}}}fn read<T:A>(x:T)->T::Item{return T::select(x);}fn relay<U>(x:U)->U::Item where U:A{return read<U>(x);}fn other<T:B>(x:T)->T::Item{return T::select(x);}fn main()->u64{let x=Owner::Value(Exact::Value(20));let p=relay<Owner>(x);let y=Owner::Value(Exact::Value(20));let q=other<Owner>(y);match p{Exact::Value(a)=>{match q{Different::Value(b)=>{return a+b;},}},}}";
    for profile in [BuildProfile::Debug,BuildProfile::Release] {
        let a=compile_with_modules_and_profile(source,&modules,profile).unwrap();verify_memoryless(a.wasm()).unwrap();assert_eq!(execute(&a,100_000).unwrap(),Value::U64(42));
        let wrong=source.replace("fn read<T:A>","fn read<T:B>");
        assert!(compile_with_modules_and_profile(&wrong,&modules,profile).is_err());
    }
}

#[test]
fn bounded_projection_definition_cannot_capture_caller_same_spelled_parameter() {
    let source="trait A{type Item;fn select(x:Self)->Self::Item;}#[copy]struct Payload{v:u64}#[copy]struct Counter{v:u64}impl A for Counter{type Item=Payload;fn select(x:Self)->Payload{return Payload{v:x.v};}}fn read<Payload:A>(x:Payload)->Payload::Item{return Payload::select(x);}fn main()->u64{let x=Counter{v:42};let y=read<Counter>(x);return y.v;}";
    for profile in [BuildProfile::Debug,BuildProfile::Release] {
        let a=compile_with_modules_and_profile(source,&[],profile).unwrap();verify_memoryless(a.wasm()).unwrap();assert_eq!(execute(&a,100_000).unwrap(),Value::U64(42));
    }
}

#[test]
fn bounded_projection_uses_nested_concrete_signature_layout() {
    let source="trait A{type Item;fn pair(x:Self,y:Self::Item)->(Self::Item,u64);}#[copy]struct Counter{v:u64}impl A for Counter{type Item=u64;fn pair(x:Self,y:u64)->(u64,u64){return(x.v,y);}}fn pair<T:A>(x:T,y:T::Item)->(T::Item,u64){return T::pair(x,y);}fn main()->u64{let x=Counter{v:40};let(a,b)=pair<Counter>(x,2);return a+b;}";
    for profile in [BuildProfile::Debug,BuildProfile::Release] {
        let a=compile_with_modules_and_profile(source,&[],profile).unwrap();verify_memoryless(a.wasm()).unwrap();assert_eq!(execute(&a,100_000).unwrap(),Value::U64(42));
    }
}

#[test]
fn projected_associated_type_instantiates_generic_nominal_before_layout() {
    let source="#[copy]struct Box<T>{v:T}impl<U> Box<U>{fn make(v:U)->Self{return Self{v:v};}}fn build<V,P>(v:V)->P{return P::make(v);}trait A{type Item;fn get(x:Self)->Self::Item;}#[copy]struct Counter{v:u64}impl A for Counter{type Item=Box<u64>;fn get(x:Self)->Box<u64>{return build<u64,Box<u64>>(x.v);}}fn read<T:A>(x:T)->T::Item{return T::get(x);}fn main()->u64{let x=Counter{v:42};let y=read<Counter>(x);return y.v;}";
    let nested="#[copy]struct Box<T>{v:T}impl<U> Box<U>{fn make(v:U)->Self{return Self{v:v};}}fn build<V,P>(v:V)->P{return P::make(v);}trait A{type Item;fn get(x:Self)->Box<Self::Item>;}#[copy]struct Counter{v:u64}impl A for Counter{type Item=u64;fn get(x:Self)->Box<u64>{return build<u64,Box<u64>>(x.v);}}fn read<T:A>(x:T)->Box<T::Item>{return T::get(x);}fn main()->u64{let x=Counter{v:42};let y=read<Counter>(x);return y.v;}";
    for src in [source,nested] {for profile in [BuildProfile::Debug,BuildProfile::Release] {
        let a=compile_with_modules_and_profile(src,&[],profile).unwrap();verify_memoryless(a.wasm()).unwrap();assert_eq!(execute(&a,100_000).unwrap(),Value::U64(42));
    }}
}

#[test]
fn projections_keep_multiple_bound_parameters_and_overlapping_owner_separate() {
    let source="trait First{type Item;fn value(x:Self)->Self::Item;}trait Second{type Item;fn value(x:Self)->Self::Item;}#[copy]struct Counter{v:u64}impl First for Counter{type Item=u64;fn value(x:Self)->u64{return x.v;}}impl Second for Counter{type Item=bool;fn value(x:Self)->bool{return x.v==42;}}fn both<A:First,B:Second>(x:A,y:B)->(A::Item,B::Item){return(A::value(x),B::value(y));}fn main()->u64{let x=Counter{v:42};let(a,b)=both<Counter,Counter>(x,x);if b{return a;}return 0;}";
    for profile in [BuildProfile::Debug,BuildProfile::Release] {
        let a=compile_with_modules_and_profile(source,&[],profile).unwrap();verify_memoryless(a.wasm()).unwrap();assert_eq!(execute(&a,100_000).unwrap(),Value::U64(42));
    }
}

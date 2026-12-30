pub const VALID: &str = r#"
#[noncopy] struct Node<T>{value:T,next:Handle<Node<T>>}
resource Handle<T>;
fn transfer(n:Node<u64>)->Node<u64>{return n;}
fn take_next(n:Node<u64>)->Handle<Node<u64>>{return n.next;}
fn pass(h:Handle<Node<u64>>)->Handle<Node<u64>>{return h;}
fn main()->u64{return 42;}
"#;
pub const INVALID: &[&str] = &[
    "resource Handle<T>; #[noncopy] struct A<T>{next:Handle<A<Handle<T>>>} fn f(a:A<u64>)->A<u64>{return a;} fn main()->u64{return 42;}",
    "resource Handle<T>; fn f(h:Handle<u64>)->Handle<bool>{return h;} fn main()->u64{return 42;}",
    "resource Handle<T>; fn f(h:Handle)->Handle{return h;} fn main()->u64{return 42;}",
    "resource Handle<T>; fn f(h:Handle<u64,bool>)->Handle<u64,bool>{return h;} fn main()->u64{return 42;}",
    "resource Handle<T>; fn f(h:Handle<u64>)->u64{return 42;} fn main()->u64{return 42;}",
    "resource Handle<T>; fn f()->Handle<u64>{return 42;} fn main()->u64{return 42;}",
    "resource Handle<T,T>; fn main()->u64{return 42;}",
    "resource Handle<u64>; fn main()->u64{return 42;}",
    "resource Handle<T>; resource Handle; fn main()->u64{return 42;}",
    "resource Handle<T>; #[copy] struct A<T>{next:Handle<A<T>>} fn f(a:A<u64>)->A<u64>{return a;} fn main()->u64{return 42;}",
    "resource Handle<T>; #[noncopy] struct A<T>{next:A<T>,h:Handle<T>} fn f(a:A<u64>)->A<u64>{return a;} fn main()->u64{return 42;}",
    "resource Handle<T>; #[noncopy] struct Node<T>{value:T,next:Handle<Node<T>>} fn bad(h:Handle<Node<u64>>)->Handle<Node<bool>>{return h;} fn main()->u64{return 42;}",
];
pub const IMPORT_SOURCE: &str = "use model::Handle as H; use model::Handle as Alias; fn pass(x:H<u64>)->Alias<u64>{return x;} fn main()->u64{return 42;}";
pub const IMPORT_INVALID: &str = "use model::Handle as H; use other::Handle as O; fn pass(x:H<u64>)->O<u64>{return x;} fn main()->u64{return 42;}";
pub const PRIVATE_INVALID: &str = "use private_model::Handle as H; fn pass(x:H<u64>)->H<u64>{return x;} fn main()->u64{return 42;}";
pub const MODULES: &[natk_core::SourceModule<'static>] = &[
    natk_core::SourceModule {
        path: "model",
        source: "pub resource Handle<T>;",
    },
    natk_core::SourceModule {
        path: "other",
        source: "pub resource Handle<T>;",
    },
    natk_core::SourceModule {
        path: "private_model",
        source: "resource Handle<T>;",
    },
];
pub fn assert_signatures(wasm: &[u8]) {
    use wasmparser::{Parser, Payload, ValType};
    let mut types = Vec::new();
    let mut functions = Vec::new();
    let mut bodies = 0usize;
    for payload in Parser::new(0).parse_all(wasm) {
        match payload.unwrap() {
            Payload::TypeSection(section) => {
                for t in section.into_iter_err_on_gc_types() {
                    let t = t.unwrap();
                    types.push((t.params().to_vec(), t.results().to_vec()));
                }
            }
            Payload::FunctionSection(section) => {
                functions.extend(section.into_iter().map(Result::unwrap))
            }
            Payload::CodeSectionEntry(_) => bodies += 1,
            _ => {}
        }
    }
    assert_eq!(functions.len(), bodies);
    let signatures: Vec<_> = functions
        .iter()
        .map(|i| types[*i as usize].clone())
        .collect();
    let i = ValType::I64;
    assert!(signatures.contains(&(vec![i, i], vec![i, i])));
    assert!(signatures.contains(&(vec![i, i], vec![i])));
    assert!(signatures.contains(&(vec![i], vec![i])));
}

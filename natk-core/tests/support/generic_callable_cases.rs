pub const VALID: &[&str] = &[
    r#"#[copy] struct Pair<T>{value:T,stamp:u64}
    fn make<T>(value:T)->Pair<T>{return Pair{value:value,stamp:7};}
    fn id<T>(x:T)->T{return x;}
    fn main()->u64{let a=make<u64>(35);let b=id<Pair<u64>>(a);return b.value+b.stamp;}"#,
    r#"#[copy] struct Wrap<T>{value:T}
    fn wrap<T>(x:T)->Wrap<T>{return Wrap{value:x};}
    fn relay<T>(x:T)->Wrap<T>{let w:Wrap<T> = wrap<T>(x);return w;}
    fn main()->u64{let w=relay<u64>(42);return w.value;}"#,
    r#"fn id<T>(x:T)->T{return x;}
    fn main()->u64{let (n,flag)=id<(u64,bool)>((42,true));if flag{return n;}return 0;}"#,
    r#"enum Option<T>{None,Some(T)}
    #[copy] struct Pair<T>{n:T,b:bool}
    fn wrap<T>(x:T)->Option<T>{return Some(x);}
    fn main()->u64{let p:Pair<u64> = Pair{n:42,b:true};let result=wrap<Pair<u64>>(p);match result{Some(v)=>{if v.b{return v.n;}return 0;},None=>{return 0;},}}"#,
    r#"#[copy] struct Pair<A,B>{first:A,second:B}
    fn id<T>(x:T)->T{return x;} fn relay<T>(x:T)->T{return id<T>(x);}
    fn main()->u64{let a:Pair<u64,bool> = Pair{first:35,second:true};let b:Pair<bool,u64> = Pair{first:true,second:7};let x=relay<Pair<u64,bool>>(a);let y=relay<Pair<bool,u64>>(b);if x.second&&y.first{return x.first+y.second;}return 0;}"#,
];
pub const OWNER_ONLY: &str = r#"
resource Handle<T>;
#[copy] struct Brand{marker:u64}
#[noncopy] struct Node<T,B>{value:T,next:Handle<Node<T,B>>}
fn id<T>(x:T)->T{return x;}
fn inspect<T>(x:&Handle<T>)->u64{return 7;}
fn relay(x:Handle<Node<u64,Brand>>)->Handle<Node<u64,Brand>>{let n:u64=inspect<Node<u64,Brand>>(&x);return id<Handle<Node<u64,Brand>>>(x);}
fn main()->u64{return 42;}
"#;
pub const INVALID: &[&str] = &[
    "fn reserve<T>(x:T)->T{return x;} #[copy] struct M{x:u64} fn main()->u64{return M::reserve<u64>(42);}",
    "resource Handle<T>; fn inspect<T>(x:&Handle<T>)->u64{return 7;} fn wrong(x:Handle<u64>)->Handle<u64>{let n:u64=inspect<bool>(&x);return x;} fn main()->u64{return 42;}",
    "resource Handle<T>; #[copy] struct A{marker:u64} #[copy] struct B{marker:u64} #[noncopy] struct Node<T,Brand>{value:T,next:Handle<Node<T,Brand>>} fn id<T>(x:T)->T{return x;} fn wrong(x:Handle<Node<u64,A>>)->Handle<Node<u64,B>>{return id<Handle<Node<u64,B>>>(x);} fn main()->u64{return 42;}",
    "fn id<T>(x:T)->T{return x;} #[copy] struct Pair<T>{v:T} fn main()->u64{let b:Pair<bool> = Pair{v:true};let a=id<Pair<u64>>(b);return a.v;}",
    "resource Handle<T>; fn id<T>(x:T)->T{return x;} fn wrong(h:Handle<u64>)->Handle<bool>{return id<Handle<bool>>(h);} fn main()->u64{return 42;}",
    "fn id<T>(x:T)->T{return x;} fn main()->u64{return id<Unknown>(42);}",
    "fn id<T>(x:T)->T{return x;} fn main()->u64{return id<u64,bool>(42);}",
    "#[copy] struct Box<T>{v:T} fn grow<T>(x:T)->u64{let a:Box<T> = Box{v:x};return grow<Box<T>>(a);}fn main()->u64{return grow<u64>(42);}",
];
pub const MODULES: &[natk_core::SourceModule<'static>] = &[
    natk_core::SourceModule {
        path: "generic",
        source: "pub fn identity<T>(x:T)->T{return x;}",
    },
    natk_core::SourceModule {
        path: "model",
        source: "#[copy] pub struct Pair<T>{pub v:T,pub stamp:u64}",
    },
];
pub const IMPORT_SOURCE: &str = "use generic::identity as id;use generic::identity as again;use model::Pair as P;fn main()->u64{let a:P<u64> = P{v:35,stamp:7};let b=id<P<u64>>(a);let c=again<P<u64>>(b);return c.v+c.stamp;}";

pub fn count_defined_signature(
    wasm: &[u8],
    params: &[wasmparser::ValType],
    results: &[wasmparser::ValType],
) -> usize {
    use wasmparser::{Parser, Payload};
    let mut types = Vec::new();
    let mut functions = Vec::new();
    let mut bodies = 0;
    for payload in Parser::new(0).parse_all(wasm) {
        match payload.unwrap() {
            Payload::TypeSection(section) => {
                types.extend(section.into_iter_err_on_gc_types().map(Result::unwrap))
            }
            Payload::FunctionSection(section) => {
                functions.extend(section.into_iter().map(Result::unwrap))
            }
            Payload::CodeSectionEntry(_) => bodies += 1,
            _ => {}
        }
    }
    assert_eq!(functions.len(), bodies);
    functions
        .iter()
        .filter(|i| {
            let t = &types[**i as usize];
            t.params() == params && t.results() == results
        })
        .count()
}

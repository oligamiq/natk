// Stage2C target source; all cases below will need an actual RED before edits.
pub const DECL: &str = r#"
#[copy]pub struct Box<T>{hidden:T,pub stamp:u64}
impl<U> Box<U>{
    pub fn make(v:U)->Self{return Self{hidden:v,stamp:7};}
    pub fn get(x:Self)->U{return x.hidden;}
    pub fn with<V>(x:Self,v:V)->(Self,V){return (x,v);}
    pub fn relay(x:Self)->Self{return Self::make(Self::get(x));}
    fn private(x:Self)->U{return x.hidden;}
    pub fn own_private(x:Self)->U{return Self::private(x);}
    fn private_with<V>(x:Self,v:V)->V{return v;}
    pub fn own_generic<V>(x:Self,v:V)->V{return Self::private_with<V>(x,v);}
}
"#;
pub const CALLERS: &str = r#"
fn build<V,P>(v:V)->P{return P::make(v);}
fn read<V,P>(x:P)->V{return P::get(x);}
fn relay<P>(x:P)->P{return P::relay(x);}
fn attach<P,V>(x:P,v:V)->(P,V){return P::with<V>(x,v);}
fn own<V,P>(x:P)->V{return P::own_private(x);}
fn own_generic<P,V>(x:P,v:V)->V{return P::own_generic<V>(x,v);}
"#;
pub const MAIN: &str = r#"
fn main()->u64{
    let a:Box<u64> = build<u64,Box<u64>>(35);
    let b:Box<bool> = build<bool,Box<bool>>(true);
    let (c,k)=attach<Box<u64>,u64>(relay<Box<u64>>(a),7);
    let (d,flag)=attach<Box<bool>,bool>(b,true);
    let (e,zero)=attach<Box<bool>,u64>(d,0);
    let (f,check)=attach<Box<u64>,bool>(c,true);
    if read<bool,Box<bool>>(e)&&flag&&check{return own<u64,Box<u64>>(f)+own_generic<Box<u64>,u64>(f,k)+zero;}
    return 0;
}
"#;
pub fn positive() -> String {
    format!("{DECL}{CALLERS}{MAIN}")
}
pub fn imported() -> String {
    format!(
        "use model::Box as Item;{CALLERS}{}",
        MAIN.replace("Box<", "Item<")
    )
}
pub const BAD_DECLS: &[&str] = &[
    "enum Wrapped<T>{Val(T),Empty}impl<U> Wrapped<U>{fn Val(x:U)->Self{return Self::Val(x);}}fn main()->u64{return 0;}",
    "#[copy]struct Box<T>{v:T}impl<U,U> Box<U>{fn get(x:Self)->u64{return 42;}}fn main()->u64{return 0;}",
    "#[copy]struct Box<T>{v:T}impl<U,V> Box<U>{fn get(x:Self)->u64{return 42;}}fn main()->u64{return 0;}",
    "#[copy]struct Box<T>{v:T}impl<U> Box<u64>{fn get(x:Self)->u64{return 42;}}fn main()->u64{return 0;}",
    "#[copy]struct Box<T>{v:T}impl<U> Box<U>{fn get<U>(x:Self)->U{return x.v;}}fn main()->u64{return 0;}",
    "#[copy]struct Box<T>{v:T}impl<Self> Box<Self>{fn get(x:Self)->u64{return 42;}}fn main()->u64{return 0;}",
    "#[copy]struct Box<T>{v:T}impl<U> Box<U>{fn get(x:Self)->Missing{return 42;}}fn main()->u64{return 0;}",
    "#[copy]struct Box<T>{v:T}impl<U> Box<U>{fn get(x:Self)->U{return x.v;}}impl<V> Box<V>{fn get(x:Self)->V{return x.v;}}fn main()->u64{return 0;}",
    "#[copy]struct Box<T>{v:T}impl<M:Memory> Box<M>{fn get(x:Self)->M{return x.v;}}fn main()->u64{return 0;}",
];
pub const BAD_BODIES: &[&str] = &[
    "fn main()->u64{let a:Box<u64> = build<u64,Box<u64>>(42);return read<u64,Box<bool>>(a);}",
    "fn wrong<P>(x:P)->P{return P::with(x,7);}fn main()->u64{let a:Box<u64> = build<u64,Box<u64>>(42);let b=wrong<Box<u64>>(a);return read<u64,Box<u64>>(b);}",
    "fn wrong<P>(x:P)->P{return P::with<u64,bool>(x,7);}fn main()->u64{let a:Box<u64> = build<u64,Box<u64>>(42);let b=wrong<Box<u64>>(a);return read<u64,Box<u64>>(b);}",
    "fn get<V>(x:V)->u64{return 42;}#[copy]struct Other<T>{v:T}fn wrong<P>(x:P)->u64{return P::get(x);}fn main()->u64{let a:Other<u64> = Other{v:1};return wrong<Other<u64>>(a);}",
];
pub const FOREIGN_PRIVATE: &str = "use model::Box;fn build<V,P>(v:V)->P{return P::make(v);}fn wrong<P>(x:P)->u64{return P::private(x);}fn main()->u64{let a:Box<u64> = build<u64,Box<u64>>(42);return wrong<Box<u64>>(a);}";
pub const GENERIC_RESOURCE: &str = r#"
pub resource Token<T>;
impl<U> Token<U>{pub fn identity(x:Self)->Self{return x;}}
fn pass<P>(x:P)->P{return P::identity(x);}
fn forward(x:Token<u64>)->Token<u64>{return pass<Token<u64>>(x);}
fn forward_bool(x:Token<bool>)->Token<bool>{return pass<Token<bool>>(x);}
fn main()->u64{return 42;}
"#;
pub const GENERIC_ENUM: &str = r#"
enum Wrapped<T>{Val(T),Empty}
impl<U> Wrapped<U>{
  pub fn from(x:U)->Self{return Self::Val(x);}
  pub fn read(x:Self,default:U)->U{match x{Self::Val(v)=>{return v;},Self::Empty=>{return default;},}}
  pub fn Val<V>(x:U,ignored:V)->Self{return Self::Val(x);}
}
fn build<V,P>(v:V)->P{return P::from(v);}
fn build_method<P,V>(v:V)->P{return P::Val<bool>(v,true);}
fn read<V,P>(x:P,d:V)->V{return P::read(x,d);}
fn main()->u64{
 let a:Wrapped<u64> = build<u64,Wrapped<u64>>(35);
 let b:Wrapped<u64> = build_method<Wrapped<u64>,u64>(7);
 return read<u64,Wrapped<u64>>(a,0)+read<u64,Wrapped<u64>>(b,0);
}
"#;
pub const UNREGISTERED_BOUND: &str = "#[copy]struct Box<T>{v:T}impl<M:Memory> Box<M>{fn get(x:Self)->M{return x.v;}}fn main()->u64{return 0;}";

pub const FOREIGN_GENERIC_PRIVATE: &str = "use model::Box;fn build<V,P>(v:V)->P{return P::make(v);}fn wrong<P>(x:P)->u64{return P::private_with<u64>(x,42);}fn main()->u64{let a:Box<u64> = build<u64,Box<u64>>(42);return wrong<Box<u64>>(a);}";
pub const SAME_NAMED_ROOT: &str = "use one::Box as L;use two::Box as R;fn tag<M>(x:u64)->u64{return M::tag(x);}fn main()->u64{return tag<L<u64>>(39)+tag<R<u64>>(0);}";
pub const SAME_NAMED_ONE: &str =
    "#[copy]pub struct Box<T>{hidden:T}impl<U> Box<U>{pub fn tag(x:U)->U{return x+1;}}";
pub const SAME_NAMED_TWO: &str =
    "#[copy]pub struct Box<T>{hidden:T}impl<U> Box<U>{pub fn tag(x:U)->U{return x+2;}}";
pub fn same_named_registry() -> [natk_core::SourceModule<'static>; 2] {
    [
        natk_core::SourceModule {
            path: "one",
            source: SAME_NAMED_ONE,
        },
        natk_core::SourceModule {
            path: "two",
            source: SAME_NAMED_TWO,
        },
    ]
}

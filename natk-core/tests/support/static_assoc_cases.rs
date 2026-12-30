pub const VALID: &[&str] = &[
    r#"#[copy] struct Toolbox{marker:u64}
    impl Toolbox{pub fn new(x:u64)->Self{return Self{marker:x};}fn get(x:Self)->u64{return x.marker;}pub fn run()->u64{return Self::get(Self::new(42));}}
    fn main()->u64{return Toolbox::run();}"#,
    r#"#[copy] struct A{marker:u64} #[copy] struct B{marker:u64}
    impl A{pub fn amount()->u64{return 35;}} impl B{pub fn amount()->u64{return 7;}}
    fn amount()->u64{return 999;}
    fn through<M>()->u64{return M::amount();}
    fn main()->u64{return through<A>()+through<B>();}"#,
    r#"#[copy] struct A{marker:u64}
    fn id<T>(x:T)->T{return x;}
    impl A{pub fn new(x:u64)->Self{return Self{marker:x};}pub fn relay<T>(x:Self, y:T)->Self{return id<Self>(x);}}
    fn main()->u64{return A::relay<bool>(A::new(42),true).marker;}"#,
    r#"#[copy] struct A{marker:u64}
    impl A{pub fn main()->u64{return 42;}}
    fn main()->u64{return A::main();}"#,
    r#"enum E{Some(u64),None}
    impl E{pub fn new(x:u64)->Self{return Self::Some(x);}pub fn get(x:Self)->u64{match x{Self::Some(value)=>{return value;},Self::None=>{return 0;},}}}
    fn main()->u64{return E::get(E::new(42));}"#,
    r#"enum M{amount(u64)} #[copy] struct A{marker:u64}
    impl A{pub fn amount(x:u64)->u64{return x;}}
    fn through<M>(x:u64)->u64{return M::amount(x);}
    fn main()->u64{return through<A>(42);}"#,
    r#"#[copy] struct A{marker:u64}
    impl A{pub fn same<A>(x:Self)->Self{return x;}fn get(x:Self)->u64{return x.marker;}pub fn route<A>(x:Self,y:A)->u64{return Self::get(x);}}
    fn main()->u64{let value=A::same<u64>(A{marker:42});return A::route<bool>(value,true);}"#,
    r#"enum Self<T>{A(T),B} enum E{A(u64),B}
    impl E{pub fn new(x:u64)->Self{return Self::A(x);}pub fn get(x:Self)->u64{let n=match x{Self::A(v)=>v,Self::B=>return 0,};return n;}}
    fn main()->u64{return E::get(E::new(42));}"#,
    r#"enum State{Start,Done}
    impl State{pub fn run(x:Self)->u64{return 'dispatch: match x{Self::Start=>{continue 'dispatch Self::Done;},Self::Done=>{break 'dispatch 42;},};}}
    fn main()->u64{return State::run(State::Start);}"#,
    r#"#[copy] struct A{marker:u64} impl A{pub fn create<A>(x:u64)->Self{return Self{marker:x};}}
    fn main()->u64{return A::create<bool>(42).marker;}"#,
    r#"enum Self{Empty,Named{x:u64,y:bool}} enum E{Named{x:u64,y:bool},Empty}
    impl E{pub fn new(x:u64)->Self{return Self::Named{x:x,y:true};}pub fn get(x:Self)->u64{match x{Self::Named{x,y}=>{if y{return x;}return 0;},Self::Empty=>{return 0;},}}}
    fn main()->u64{return E::get(E::new(42));}"#,
    r#"enum E{X(u64)} impl E{pub fn X<T>(x:T)->T{return x;}}
    fn main()->u64{let e:E=E::X(35);match e{E::X(x)=>{return x+E::X<u64>(7);},}}"#,
    r#"enum E{X(u64)} impl E{}
    fn main()->u64{match E::X(42){E::X(x)=>{return x;},}}"#,
];
pub const INVALID: &[&str] = &[
    "enum M{Done} #[copy] struct A{marker:u64} fn through<M>()->u64{let e=M::Done;match e{M::Done=>{return 42;},}} fn main()->u64{return through<A>();}",
    "#[copy] struct M{x:u64} #[copy] struct A{marker:u64} fn through<M>()->u64{let v=M{x:42};return v.x;} fn main()->u64{return through<A>();}",
    "enum M{N{x:u64}} #[copy] struct A{marker:u64} fn through<M>()->u64{let v=M::N{x:42};match v{N{x}=>{return x;},}} fn main()->u64{return through<A>();}",
    "enum M{Done} #[copy] struct A{marker:u64} fn make()->M{return M::Done;} fn through<M>()->u64{match make(){M::Done=>{return 42;},}} fn main()->u64{return through<A>();}",
    "#[copy] struct A{marker:u64} impl A{pub fn same<A>(x:Self)->Self{return x;}} fn main()->u64{return A::same<u64>(42);}",
    "enum Self<T>{A(T),B} fn make()->Self<u64>{return Self::A(42);} #[copy] struct Toolbox{marker:u64} impl Toolbox{pub fn bad()->u64{match make(){Self::A(x)=>{return x;},Self::B=>{return 0;},}}} fn main()->u64{return Toolbox::bad();}",
    "#[copy] struct Self<T>{x:T} enum E{Empty} fn make()->Self<u64>{return Self{x:42};} impl E{pub fn bad()->u64{let mut v=make();v=Self{x:42};return v.x;}} fn main()->u64{return E::bad();}",
    "enum M{wanted(u64)} #[copy] struct A{marker:u64} fn through<M>(x:u64)->u64{let v=M::wanted(x);match v{wanted(n)=>{return n;},}} fn main()->u64{return through<A>(42);}",
    "#[copy] struct A{marker:u64} #[copy] struct B{marker:u64} impl A{pub fn id<T>(x:Self)->Self{return x;}} fn main()->u64{let b:B=B{marker:42};return A::id<bool>(b).marker;}",
    "#[copy] struct A{marker:u64} #[copy] struct B{marker:u64} impl A{pub fn id(x:Self)->Self{return x;}} fn main()->u64{let b:B=B{marker:42};return A::id(b).marker;}",
    "#[copy] struct A{marker:u64} impl A{pub fn bad<Self>(x:Self)->Self{return x;}} fn main()->u64{return 42;}",
    "#[copy] struct A{marker:u64} impl A{pub fn bad(x:Self<u64>)->Self{return x;}} fn main()->u64{return 42;}",
    "fn no_owner(x:Self)->u64{return 42;}fn main()->u64{return 42;}",
    "enum E{Some(u64)} impl E{pub fn Some(x:u64)->Self{return E::Some(x);}} fn main()->u64{return 42;}",
    "#[copy] struct A{marker:u64} impl A{pub fn id<T>(x:T)->T{return x;}} fn main()->u64{return A::id(42);}",
    "#[copy] struct A{marker:u64} impl A{pub fn id(x:u64)->u64{return x;}} fn main()->u64{return A::id<u64>(42);}",
    "#[copy] struct A{marker:u64} impl A{pub fn id(x:u64)->u64{return x;}}fn main()->u64{return id(42);}",
];
pub const MODULES: &[natk_core::SourceModule<'static>] = &[natk_core::SourceModule {
    path: "toolbox",
    source: r#"#[copy] pub struct Toolbox{pub marker:u64}
      impl Toolbox{fn hidden(x:u64)->Self{return Self{marker:x};} pub fn new(x:u64)->Self{return Self::hidden(x);} pub fn get(x:Self)->u64{return x.marker;}}"#,
}];
pub const IMPORT_SOURCE: &str = "use toolbox::Toolbox as A;use toolbox::Toolbox as B;fn through<M>(x:u64)->A{return M::new(x);}fn main()->u64{return B::get(through<A>(42));}";
pub const INVALID_MODULE: &[&str] = &[
    "use toolbox::Toolbox as A;fn main()->u64{return A::hidden(42).marker;}",
    "use toolbox::Toolbox as A;fn through<M>(x:u64)->A{return M::hidden(x);}fn main()->u64{return through<A>(42).marker;}",
];

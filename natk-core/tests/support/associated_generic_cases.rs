pub const VALID: &[&str] = &[
    r#"#[copy] struct Toolbox{marker:u64}
    impl Toolbox{pub fn echo<T>(x:T)->T{return x;}}
    fn through<M>(x:u64)->u64{return M::echo<u64>(x);}
    fn main()->u64{return through<Toolbox>(42);}"#,
    r#"#[copy] struct A{marker:u64} #[copy] struct B{marker:u64}
    impl A{pub fn compute<T>(x:T, stamp:u64)->u64{return stamp+1;}}
    impl B{pub fn compute<T>(x:T, stamp:u64)->u64{return stamp+2;}}
    fn compute<T>(x:T, stamp:u64)->u64{return 999;}
    fn through<M>(x:u64)->u64{return M::compute<u64>(x,x);}
    fn main()->u64{return through<A>(19)+through<B>(20);}"#,
    r#"#[copy] struct A{marker:u64}
    impl A{fn pass<T>(x:T)->T{return x;}}
    impl A{pub fn route<T>(x:T)->T{return A::pass<T>(x);}}
    fn main()->u64{return A::route<u64>(42);}"#,
    r#"#[copy] struct A{marker:u64}
    impl A{pub fn main<T>(x:T)->T{return x;}}
    fn main()->u64{return A::main<u64>(42);}"#,
    r#"#[copy] struct M{marker:u64} #[copy] struct Toolbox{marker:u64} #[copy] struct Wrap<T>{value:T}
    impl M{pub fn echo<T>(x:T)->u64{return 999;}}
    impl Toolbox{pub fn echo<T>(x:T)->T{return x;}}
    fn through<M>(x:u64)->u64{let M:u64=7;let a:Wrap<u64> = Wrap{value:x};let b=M::echo<Wrap<u64>>(a);return b.value+M;}
    fn main()->u64{return through<Toolbox>(35);}"#,
];
pub const INVALID: &[&str] = &[
    "#[copy] struct A{marker:u64} fn echo<T>(x:T)->T{return x;} fn main()->u64{return A::echo<u64>(42);}",
    "#[copy] struct A{marker:u64} #[copy] struct B{marker:u64} impl A{pub fn echo<T>(x:T)->T{return x;}} fn through<M>(x:u64)->u64{return M::echo<u64>(x);} fn main()->u64{return through<B>(42);}",
    "#[copy] struct A{marker:u64} impl A{fn echo<T>(x:T)->T{return x;}} impl A{fn echo<T>(x:T)->T{return x;}} fn main()->u64{return 42;}",
    "#[copy] struct A{marker:u64} impl A{fn bad<T>(x:Unknown)->T{return x;}} fn main()->u64{return 42;}",
    "#[copy] struct A{marker:u64} impl A{fn bad<T>(x:T,x:T)->T{return x;}} fn main()->u64{return 42;}",
    "#[copy] struct A{marker:u64} #[copy] struct Wrap<T>{value:T} impl A{fn bad<T>(x:Wrap<T,bool>)->T{return 1;}} fn main()->u64{return 42;}",
    "#[copy] struct A{marker:u64} #[copy] struct Wrap<T>{value:T} impl A{fn bad<T>(x:Wrap)->T{return 1;}} fn main()->u64{return 42;}",
    "#[copy] struct A{marker:u64} impl A{fn invalid<T,T>(x:T)->T{return x;}} fn main()->u64{return 42;}",
    "#[copy] struct A{marker:u64} impl A{#[flavor] fn invalid<T>(x:T)->T{return x;}} fn main()->u64{return 42;}",
    "#[copy] struct A<T>{marker:T} impl A{fn invalid<T>(x:T)->T{return x;}} fn main()->u64{return 42;}",
    "impl Missing{pub fn echo<T>(x:T)->T{return x;}} fn main()->u64{return 42;}",
    "#[copy] struct A{marker:u64} impl A{pub fn echo<T>(x:T)->T{return x;}} fn main()->u64{return A::echo<u64,bool>(42);}",
    "#[copy] struct A{marker:u64} impl A{pub fn echo<T>(x:T)->T{return x;}} fn main()->u64{return echo<u64>(42);}",
];
pub const MODULES: &[natk_core::SourceModule<'static>] = &[
    natk_core::SourceModule {
        path: "toolbox",
        source: r#"#[copy] pub struct Toolbox{pub marker:u64}
      impl Toolbox{pub fn echo<T>(x:T)->T{return Toolbox::private<T>(x);} fn private<T>(x:T)->T{return x;}}"#,
    },
    natk_core::SourceModule {
        path: "foreign",
        source: r#"use toolbox::Toolbox as T; impl T{pub fn foreign<T>(x:T)->T{return x;}} pub fn attach()->u64{return 1;}"#,
    },
];
pub const IMPORT_SOURCE: &str = "use toolbox::Toolbox as A;use toolbox::Toolbox as B; fn through<M>(x:u64)->u64{return M::echo<u64>(x);} fn main()->u64{return through<A>(35)+B::echo<u64>(7);}";
pub const INVALID_MODULE: &[&str] = &[
    "use toolbox::Toolbox as A;fn main()->u64{return A::private<u64>(42);}",
    "use toolbox::Toolbox as A;fn through<M>(x:u64)->u64{return M::private<u64>(x);}fn main()->u64{return through<A>(42);}",
    "use toolbox::Toolbox as A;impl A{pub fn extra<T>(x:T)->T{return x;}}fn main()->u64{return A::extra<u64>(42);}",
    "use foreign::attach;fn main()->u64{return 42;}",
];

pub fn defined_functions(bytes: &[u8]) -> u32 {
    wasmparser::Parser::new(0)
        .parse_all(bytes)
        .find_map(|section| match section.unwrap() {
            wasmparser::Payload::FunctionSection(functions) => Some(functions.count()),
            _ => None,
        })
        .expect("actual function section")
}

pub const COPY_EXPLICIT: &str = r#"
#[copy]struct Counter{value:u64}
impl Counter{
 pub fn add(mut self,by:u64)->Self{self.value=self.value+by;return self;}
 pub fn get(self)->u64{return self.value;}
}
fn main()->u64{let a:Counter=Counter{value:14};let b=Counter::add(a,14);return Counter::get(a)+Counter::get(b);}
"#;
pub const GENERIC_EXPLICIT: &str = r#"
#[copy]struct Box<T>{hidden:T}
impl<U> Box<U>{pub fn make(x:U)->Self{return Self{hidden:x};}pub fn replace(mut self,v:U)->Self{self.hidden=v;return self;}pub fn get(self)->U{return self.hidden;}}
fn build<V,P>(x:V)->P{return P::make(x);}
fn change<V,P>(x:P,v:V)->P{return P::replace(x,v);}
fn get<V,P>(x:P)->V{return P::get(x);}
fn main()->u64{let a:Box<u64> = build<u64,Box<u64>>(0);let b=change<u64,Box<u64>>(a,42);return get<u64,Box<u64>>(b);}
"#;
pub const RESOURCE_EXPLICIT: &str = "resource R;impl R{pub fn transfer(self)->Self{return self;}}fn forward(x:R)->R{return R::transfer(x);}fn main()->u64{return 42;}";
pub const INVALID_EXPLICIT: &[&str] = &[
    "fn main(self)->u64{return 42;}",
    "fn bad(mut self)->u64{return 42;}fn main()->u64{return 0;}",
    "#[copy]struct A{x:u64}impl A{fn bad(x:u64,self)->Self{return self;}}fn main()->u64{return 42;}",
    "#[copy]struct A{x:u64}impl A{fn bad(self)->Self{self.x=42;return self;}}fn main()->u64{let a:A=A{x:0};let b=A::bad(a);return b.x;}",
    "resource R;impl R{fn transfer(self)->Self{return self;}}fn bad(x:R)->R{let y=R::transfer(x);let z=R::transfer(x);return z;}fn main()->u64{return 42;}",
    "#[copy]struct A{x:u64}impl A{fn bad(mut self,self)->Self{return self;}}fn main()->u64{return 42;}",
];

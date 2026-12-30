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
pub const LEXICAL_COPY: &str = r#"
#[copy]struct Counter{value:u64}
impl Counter{
 fn add(mut self,by:u64)->Self{self.value=self.value+by;return self;}
 pub fn sum(self,by:u64)->u64{let next=self.add(by);return self.value+next.value;}
 pub fn constant(self)->u64{return 42;}
 pub fn delegate(self)->u64{return self.constant();}
}
fn main()->u64{let a:Counter=Counter{value:14};return Counter::sum(a,14)+Counter::delegate(a)-42;}
"#;
pub const LEXICAL_GENERIC: &str = r#"
#[copy]struct Box<T>{hidden:T}
impl<U> Box<U>{
 pub fn make(x:U)->Self{return Self{hidden:x};}
 fn replace(mut self,value:U)->Self{self.hidden=value;return self;}
 pub fn get(self)->U{return self.hidden;}
 pub fn change(self,v:U)->Self{return self.replace(v);}
 pub fn read(self)->U{return self.get();}
}
fn build<V,P>(x:V)->P{return P::make(x);}
fn change<V,P>(x:P,v:V)->P{return P::change(x,v);}
fn get<V,P>(x:P)->V{return P::read(x);}
fn main()->u64{let a:Box<u64> = build<u64,Box<u64>>(0);let b=change<u64,Box<u64>>(a,42);return get<u64,Box<u64>>(b);}
"#;
pub const LEXICAL_BAD: &[&str] = &[
    "#[copy]struct A{x:u64}impl A{fn static_only()->u64{return 42;}pub fn bad(self)->u64{return self.static_only();}}fn main()->u64{let a:A=A{x:0};return A::bad(a);}",
    "#[copy]struct A{x:u64}impl A{fn get(self)->u64{return self.x;}pub fn bad(self)->u64{return self.get(1);}}fn main()->u64{let a:A=A{x:0};return A::bad(a);}",
    "#[copy]struct A{x:u64}impl A{fn get(self)->u64{return self.x;}pub fn bad(self)->u64{let self:u64=42;return self.get();}}fn main()->u64{let a:A=A{x:0};return A::bad(a);}",
    "resource R;impl R{fn transfer(self)->Self{return self;}pub fn bad(self)->Self{let y=self.transfer();let z=self.transfer();return z;}}fn main()->u64{return 42;}",
];
pub const LEXICAL_LOAN_ARGUMENT: &str = r#"
#[copy]struct Counter{value:u64}
#[noncopy]enum Cell{Value(u64)}
impl Counter{
 fn add(self,n:&mut Cell)->u64{let v:u64=n.payload;n.payload=n.payload+1;return self.value+v;}
 pub fn relay(self,n:&mut Cell)->u64{return self.add(&mut n);}
}
fn consume(n:Cell)->u64{match n{Cell::Value(v)=>{return v;},}}
fn main()->u64{let a:Counter=Counter{value:20};let mut n:Cell=Cell::Value(10);let x:u64=Counter::relay(a,&mut n);return x+consume(n)+1;}
"#;

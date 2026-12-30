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
pub const TYPED_CONCRETE: &str = r#"
#[copy]struct Counter{value:u64}
impl Counter{
 pub fn make(x:u64)->Self{return Self{value:x};}
 pub fn add(mut self,by:u64)->Self{self.value=self.value+by;return self;}
 pub fn get(self)->u64{return self.value;}
 pub fn add_twice(self,by:u64)->Self{return self.add(by).add(by);}
}
#[noncopy]enum Cell{Value(u64)}
fn source(n:&mut Cell)->Counter{let v:u64=n.payload;n.payload=n.payload+1;return Counter::make(v);}
fn argument(n:&mut Cell)->u64{let v:u64=n.payload;n.payload=n.payload+10;return v;}
fn consume(n:Cell)->u64{match n{Cell::Value(v)=>{return v;},}}
fn main()->u64{let mut n:Cell=Cell::Value(10);let result=source(&mut n).add(argument(&mut n));return result.get()+consume(n);}
"#;
pub const TYPED_RESOURCE: &str = r#"
resource R;
impl R{pub fn transfer(self)->Self{return self;}}
fn forward(x:R)->R{return x.transfer();}
fn main()->u64{return 42;}
"#;
pub const TYPED_SHADOW: &str = r#"
#[copy]struct A{x:u64}
#[copy]struct B{x:u64}
impl A{pub fn relay(self)->u64{let self:B=B{x:42};return self.get();}}
impl B{pub fn get(self)->u64{return self.x;}}
fn main()->u64{let a:A=A{x:0};return A::relay(a);}
"#;
pub const TYPED_NEGATIVE: &[&str] = &[
    "#[copy]struct A{x:u64}impl A{pub fn static_only()->u64{return 42;}}fn main()->u64{let a:A=A{x:0};return a.static_only();}",
    "#[copy]struct A{x:u64}#[copy]struct B{x:u64}impl A{pub fn get(self)->u64{return self.x;}}fn main()->u64{let b:B=B{x:42};return b.get();}",
    "resource R;impl R{fn transfer(self)->Self{return self;}}fn bad(x:R)->R{let y=x.transfer();let z=x.transfer();return z;}fn main()->u64{return 42;}",
];
pub const TYPED_ZERO_EFFECT: &str = r#"
#[copy]struct A{x:u64}
#[noncopy]enum Cell{Value(u64)}
impl A{pub fn constant(self)->u64{return 42;}}
fn source(n:&mut Cell)->A{n.payload=n.payload+1;return A{x:0};}
fn consume(n:Cell)->u64{match n{Cell::Value(v)=>{return v;},}}
fn main()->u64{let mut n:Cell=Cell::Value(0);let x:u64=source(&mut n).constant();return x+consume(n)-1;}
"#;
pub const TYPED_GENERIC_ALREADY_MATERIALIZED: &str = r#"
#[copy]struct Box<T>{hidden:T}
impl<U> Box<U>{
 pub fn make(x:U)->Self{return Self{hidden:x};}
 pub fn get(self)->U{return self.hidden;}
}
fn build<V,P>(x:V)->P{return P::make(x);}
fn get<V,P>(x:P)->V{return P::get(x);}
fn main()->u64{let a:Box<u64> = build<u64,Box<u64>>(21);return get<u64,Box<u64>>(a)+a.get();}
"#;
pub const TYPED_GENERIC_METHOD_PLAIN_REJECT: &str = r#"
#[copy]struct A{x:u64}
impl A{pub fn choose<T>(self,v:T)->T{return v;}}
fn main()->u64{let a:A=A{x:0};let x:u64=A::choose<u64>(a,42);return a.choose(x);}
"#;
pub const TYPED_TRY_RECEIVER: &str = r#"
#[copy]struct A{x:u64}
#[try(Ok,Err)]enum Attempt{Ok(A),Err(u64)}
impl A{pub fn choose(self)->Self{return Self{x:self.x+1};}}
fn source(b:bool)->Attempt{if b{return Attempt::Ok(A{x:41});}return Attempt::Err(42);}
fn relay(b:bool)->Attempt{return Attempt::Ok(source(b)?.choose());}
fn main()->u64{match relay(false){Attempt::Ok(a)=>{return a.x;},Attempt::Err(e)=>{return e;},}}
"#;
pub const TYPED_PENDING_OWNER: &str = r#"
#[noncopy]enum Cell{Value(u64)}
#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(Cell),Err(u64)}
impl Cell{pub fn keep(self,other:Cell)->Self{match other{Cell::Value(v)=>{return self;},}}}
fn fail()->Attempt{return Attempt::Err(7);}
fn forward(c:Cell)->Attempt{return Attempt::Ok(c.keep(Cell::Value(11)));}
fn main()->u64{return 42;}
"#;
pub const TYPED_MODULE_A: &str = r#"
#[copy]pub struct A{pub x:u64}
impl A{fn hidden(self)->u64{return self.x;}pub fn read(self)->u64{return self.hidden();}}
"#;
pub const TYPED_MODULE_B: &str = r#"
#[copy]pub struct A{pub x:u64}
impl A{fn hidden(self)->u64{return self.x+1;}pub fn read(self)->u64{return self.hidden();}}
"#;
pub const TYPED_MODULE_ROOT: &str = r#"
use left::A as Left;
use right::A as Right;
fn main()->u64{let a:Left=Left{x:20};let b:Right=Right{x:21};return a.read()+b.read();}
"#;
pub const TYPED_BACKING_PENDING: &str = r#"
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::length;
use std::io::input::byte;
use std::io::input::release;
#[copy]struct Counter{value:u64}
impl Counter{pub fn add(self,x:u64)->u64{return self.value+x;}}
fn helper(n:u64)->u64{let c:Counter=Counter{value:n};return c.add(2);}
async fn main()->u64{
 let acquired:Open=acquire();
 let n:u64=await test::pending_once(2);
 match acquired{
  Open::Ok(input)=>{let size:u64=length(&input);let first:u64=byte(&input,0);release(input);return size+first+helper(n);},
  Open::Err(e)=>{return e;},
 }
}
"#;
pub const TYPED_UNUSED_GENERIC_SHADOW: &str = r#"
#[copy]struct A<T>{x:T}
#[copy]struct B{x:u64}
impl<U> A<U>{pub fn unused(self)->u64{let self:B=B{x:42};return self.get();}}
impl B{pub fn get(self)->u64{return self.x;}}
fn main()->u64{return 42;}
"#;
pub const DEMAND_CHAIN: &str = r#"
#[copy]struct Box<T>{hidden:T}
impl<U> Box<U>{
 pub fn make(x:U)->Self{return Self{hidden:x};}
 pub fn replace(mut self,value:U)->Self{self.hidden=value;return self;}
 pub fn get(self)->U{return self.hidden;}
}
fn build<V,P>(x:V)->P{return P::make(x);}
fn main()->u64{let a:Box<u64> = build<u64,Box<u64>>(0);return a.replace(42).get();}
"#;
pub const DEMAND_DISTINCT: &str = r#"
#[copy]struct Box<T>{hidden:T}
impl<U> Box<U>{pub fn make(x:U)->Self{return Self{hidden:x};}pub fn get(self)->U{return self.hidden;}fn unused(self)->u64{return self.hidden;}}
fn build<V,P>(x:V)->P{return P::make(x);}
fn main()->u64{let a:Box<u64> = build<u64,Box<u64>>(42);let b:Box<bool> = build<bool,Box<bool>>(true);if b.get(){return a.get();}return 0;}
"#;
pub const DEMAND_BOUNDARIES: &str = r#"
#[copy]struct Box<T>{hidden:T}
impl<U> Box<U>{
 pub fn make(x:U)->Self{return Self{hidden:x};}
 pub fn assign(self)->U{return self.hidden;}
 pub fn cond(self)->U{return self.hidden;}
 pub fn repeat(self)->U{return self.hidden;}
 pub fn yield_value(self)->U{return self.hidden;}
 pub fn early(self)->U{return self.hidden;}
 pub fn arg(self)->U{return self.hidden;}
 pub fn end(self)->U{return self.hidden;}
}
fn build<V,P>(x:V)->P{return P::make(x);}
enum Choice{Yes,No}
fn identity(x:u64)->u64{return x;}
fn run(b:Box<bool>,v:Box<u64>,choice:Choice)->u64{
 let mut x:u64=0;x=v.assign();
 if b.cond(){x=x+1;}
 while b.repeat(){break;}
 let n:u64=match choice{Choice::Yes=>v.yield_value(),Choice::No=>return v.early(),};
 return identity(v.arg())+v.end()+x+n;
}
fn main()->u64{let b:Box<bool> = build<bool,Box<bool>>(true);let v:Box<u64> = build<u64,Box<u64>>(10);return run(b,v,Choice::Yes)+1;}
"#;
pub const DEMAND_OPAQUE: &str = r#"
resource R<T>;
impl<U> R<U>{pub fn transfer(self)->Self{return self;}}
fn forward(x:R<u64>)->R<u64>{return x.transfer();}
fn main()->u64{return 42;}
"#;
pub const DEMAND_MODULE: &str = r#"
#[copy]pub struct Box<T>{hidden:T}
impl<U> Box<U>{
 pub fn make(x:U)->Self{return Self{hidden:x};}
 fn hidden(self)->U{return self.hidden;}
 pub fn read(self)->U{return self.hidden();}
}
"#;
pub const DEMAND_MODULE_ROOT: &str = r#"
use model::Box;
fn build<V,P>(x:V)->P{return P::make(x);}
fn main()->u64{let a:Box<u64> = build<u64,Box<u64>>(42);return a.read();}
"#;
pub const DEMAND_GENERIC_SHADOW: &str = r#"
#[copy]struct A<T>{x:T}
#[copy]struct B<T>{x:T}
impl<U>A<U>{pub fn relay(self,v:U)->U{let self:B<U> = B{x:v};return self.get();}}
impl<U>B<U>{pub fn get(self)->U{return self.x;}}
fn call<V,P>(v:P,x:V)->V{return P::relay(v,x);}
fn main()->u64{let a:A<u64> = A{x:0};return call<u64,A<u64>>(a,42);}
"#;

#[path="aggregate_owner_cases.rs"]#[allow(dead_code)]mod common;
pub use common::{source,registry};

// Both variants transfer the same owner, and both return paths restore
// self.ends. Extra owner permits a real separate settlement.
pub const LINKED:&str=r#"
#[noncopy]enum Ends<T>{Empty,NonEmpty{head:T,tail:u64}}
#[noncopy]struct Linked<T>{ends:Ends<T>}
impl<U> Linked<U>{pub fn take(mut self,fallback:U)->(Self,U){
 match self.ends{
  Ends::Empty=>{self.ends=Ends::Empty;return (self,fallback);},
  Ends::NonEmpty{tail,head}=>{self.ends=Ends::NonEmpty{tail:tail,head:fallback};return (self,head);},
 }
}}
fn finish(x:Linked<TestOp>,old:TestOp)->u64{
 match x.ends{Ends::Empty=>{return consume(old);},Ends::NonEmpty{head,tail:_}=>{return consume(old)*100+consume(head);},}
}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let x:Linked<TestOp> = Linked{ends:Ends::NonEmpty{tail:0,head:a}};
 let (owner,old)=x.take(b);
 return finish(owner,old)+close_pool(p);
}
"#;
pub const MULTI:&str=r#"
#[noncopy]enum Wrapped<T>{Both{first:(T,bool),second:T,stamp:u64,unit:()},Empty}
fn pack<T>(a:T,b:T)->Wrapped<T>{return Wrapped::Both{second:b,unit:(),stamp:0,first:(a,true)};}
fn finish(x:Wrapped<TestOp>)->u64{
 match x{
  Wrapped::Both{second,stamp,first:pair,unit:_}=>{
   let (a,flag)=pair;
   if flag{return consume(a)*100+consume(second)+stamp;}
   return consume(a)+consume(second)+stamp;
  },
  Wrapped::Empty=>{return 0;},
 }
}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let x=pack<TestOp>(a,b);
 return finish(x)+close_pool(p);
}
"#;
pub const EXPR:&str=r#"
#[noncopy]enum Wrapped<T>{Both{first:T,second:T,stamp:u64},Empty}
fn pack<T>(a:T,b:T)->Wrapped<T>{return Wrapped::Both{second:b,stamp:0,first:a};}
fn finish(x:Wrapped<TestOp>)->u64{
 return match x{
  Wrapped::Both{second,first:a,stamp:_}=>consume(a)*100+consume(second),
  Wrapped::Empty=>0,
 };
}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 return finish(pack<TestOp>(a,b))+close_pool(p);
}
"#;
pub const INFLIGHT:&str=r#"
#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(TestOp),Err(u64)}
#[noncopy]enum Wrapped{Both{first:TestOp,second:TestOp},Empty}
fn fail()->Attempt{return Attempt::Err(7);}
fn bad(p:&mut TestPool)->Attempt{
 let x:Wrapped=Wrapped::Both{first:acquire(&mut p,11),second:fail()?};
 match x{Wrapped::Both{first,second}=>{consume(second);return Attempt::Ok(first);},Wrapped::Empty=>{return Attempt::Err(1);},}
}
fn main()->u64{return 42;}
"#;
pub const JOIN:&str=r#"
#[noncopy]enum Ends<T>{Empty,NonEmpty{head:T,tail:u64}}
#[noncopy]struct Linked<T>{ends:Ends<T>}
impl<U> Linked<U>{pub fn exchange(mut self)->Self{
 match self.ends{
  Ends::Empty=>{self.ends=Ends::Empty;},
  Ends::NonEmpty{tail,head}=>{self.ends=Ends::NonEmpty{head:head,tail:tail};},
 }
 return self;
}}
fn finish(x:Linked<TestOp>)->u64{match x.ends{Ends::Empty=>{return 0;},Ends::NonEmpty{head,tail:_}=>{return consume(head);},}}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let x:Linked<TestOp> = Linked{ends:Ends::NonEmpty{tail:0,head:a}};
 return finish(x.exchange())*100+consume(b)+close_pool(p);
}
"#;
pub const EXPR_TERMINAL:&str=r#"
#[noncopy]enum Wrapped<T>{Both{first:T,second:T},Empty}
fn pack<T>(a:T,b:T)->Wrapped<T>{return Wrapped::Both{second:b,first:a};}
fn finish(x:Wrapped<TestOp>)->u64{
 let n:u64=match x{Wrapped::Both{second,first}=>return consume(first)*100+consume(second),Wrapped::Empty=>0,};
 return n;
}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 return finish(pack<TestOp>(a,b))+close_pool(p);
}
"#;
pub fn positives()->Vec<(&'static str,u64)>{vec![(LINKED,1122),(MULTI,1122),(EXPR,1122),(JOIN,1122),(EXPR_TERMINAL,1122)]}
pub fn negatives()->Vec<String>{
 vec![
 LINKED.replace("#[noncopy]enum Ends", "#[copy]enum Ends"),
 LINKED.replace("Ends::NonEmpty{tail,head}=>", "Ends::NonEmpty{tail,head:_}=>").replace("return (self,head);","return (self,fallback);"),
 MULTI.replace("first:pair","first:_").replace("let (a,flag)=pair;","let flag=true;").replace("consume(a)*100+","").replace("consume(a)+",""),
 EXPR.replace("first:a","first:_").replace("consume(a)*100+",""),
 MULTI.replace("second,stamp,first:pair,unit:_","second,stamp,first:pair"),
 MULTI.replace("second,stamp,first:pair,unit:_","second,stamp,second:pair,unit:_"),
 JOIN.replace("Ends::Empty=>{self.ends=Ends::Empty;}","Ends::Empty=>{}"),
 INFLIGHT.to_owned(),
 RAW_ENTRY.to_owned(),
 EXPR_TERMINAL.replace("consume(first)*100+consume(second)","consume(first)"),
 format!("#[noncopy]enum Bad{{A{{x:u64}}}}fn main()->u64{{return 42;}}"),
 format!("#[noncopy]enum Bad{{A{{x:TestOp,y:({})}}}}fn main()->u64{{return 42;}}",(0..15).map(|_|"u64").collect::<Vec<_>>().join(",")),
 ]
}


// No explicit nonCopy product declaration: only the actual anonymous
// payload is an owner. Its class must participate in the existing gate.
pub const PURE:&str="resource R;#[noncopy]enum E{Owned{r:R,stamp:u64}}fn pass(e:E)->E{match e{E::Owned{r,stamp}=>{return E::Owned{r:r,stamp:stamp};},}}fn main()->u64{return 42;}";
pub const INPUT:&str="use std::io::input::Open;use std::io::input::acquire;use std::io::input::release;resource R;#[noncopy]enum E{Owned{r:R,stamp:u64}}fn pass(e:E)->E{return e;}fn main()->u64{match acquire(){Open::Ok(i)=>{release(i);return 42;},Open::Err(e)=>{return e;},}}";
pub const RAW_ENTRY:&str="#[noncopy]enum Raw{Owned{pool:TestPool,op:TestOp}}fn main()->Raw{let mut p:TestPool=pool();let o=acquire(&mut p,42);return Raw::Owned{pool:p,op:o};}";


pub const IMPORTED:&str=r#"
use model::Ends as E;
use model::make;
fn finish(x:E<TestOp>)->u64{
 match x{E::Full{tail:_,second:b,first:a}=>{return consume(a)*100+consume(b);},E::Empty=>{return 0;},}
}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 return finish(make<TestOp>(a,b))+close_pool(p);
}
"#;
pub fn imported_registry()->Vec<natk_core::SourceModule<'static>>{
 let mut m=registry();
 m.push(natk_core::SourceModule{path:"model",source:"#[noncopy]pub enum Ends<T>{Full{first:T,second:T,tail:u64},Empty}pub fn make<T>(a:T,b:T)->Ends<T>{return Ends::Full{second:b,tail:0,first:a};}#[noncopy]enum Secret<T>{Hidden{value:T}}pub fn private_make<T>(v:T)->Secret<T>{return Secret::Hidden{value:v};}"});
 m
}
pub const PRIVATE:&str="use model::Secret;fn bad(x:Secret<TestOp>)->TestOp{match x{Secret::Hidden{value}=>{return value;},}}fn main()->u64{return 42;}";

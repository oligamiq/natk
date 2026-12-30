#[path = "aggregate_owner_cases.rs"]
#[allow(dead_code)]
mod common;
pub use common::{source,registry};

pub const PAIR: &str = r#"
fn pack<T>(a:T,b:T)->(T,(T,bool,())){return (a,(b,true,()));}
fn main()->u64{
 let mut p:TestPool=pool();
 let op1:TestOp=acquire(&mut p,11);
 let op2:TestOp=acquire(&mut p,22);
 let pair=pack<TestOp>(op1,op2);
 let (a,inner)=pair;
 let (b,flag,_)=inner;
 if flag{return consume(a)*100+consume(b)+close_pool(p);}
 return consume(a)+consume(b)+close_pool(p);
}
"#;

pub const RECEIVER: &str = r#"
#[noncopy]struct Cell<T>{value:T}
impl<U> Cell<U>{pub fn keep(self,other:U)->(Self,U){return (self,other);}}
fn forward(x:Cell<TestOp>,b:TestOp)->(Cell<TestOp>,TestOp){return x.keep(b);}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let cell:Cell<TestOp> = Cell{value:a};
 let (owner,second)=forward(cell,b);
 return consume(owner.value)*100+consume(second)+close_pool(p);
}
"#;

pub const ENUM: &str = r#"
#[noncopy]enum Wrapped<T>{Owned((T,T)),Empty}
fn pack<T>(a:T,b:T)->Wrapped<T>{return Wrapped::Owned((a,b));}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let wrapped=pack<TestOp>(a,b);
 match wrapped{
  Wrapped::Owned(pair)=>{let (x,y)=pair;return consume(x)*100+consume(y)+close_pool(p);},
  Wrapped::Empty=>{return close_pool(p);},
 }
}
"#;

pub const TRY_SAFE: &str = r#"
#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(TestOp),Err(u64)}
fn maybe(p:&mut TestPool,yes:bool)->Attempt{if yes{return Attempt::Ok(acquire(&mut p,11));}return Attempt::Err(7);}
fn pack(p:&mut TestPool,yes:bool)->Attempt{
 let pair:(TestOp,TestOp)=(maybe(&mut p,yes)?,acquire(&mut p,22));
 let (a,b)=pair;
 consume(b);
 return Attempt::Ok(a);
}
fn main()->u64{
 let mut p:TestPool=pool();
 let failed=pack(&mut p,false);
 let mut n:u64=0;
 match failed{Attempt::Ok(o)=>{n=consume(o);},Attempt::Err(e)=>{n=e;},}
 let succeeded=pack(&mut p,true);
 match succeeded{Attempt::Ok(o)=>{return n+consume(o)+24+close_pool(p);},Attempt::Err(e)=>{return e+close_pool(p);},}
}
"#;

pub const TRY_INFLIGHT: &str = r#"
#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(TestOp),Err(u64)}
fn fail()->Attempt{return Attempt::Err(7);}
fn bad(p:&mut TestPool)->Attempt{
 let pair:(TestOp,TestOp)=(acquire(&mut p,11),fail()?);
 let (a,b)=pair;
 consume(b);
 return Attempt::Ok(a);
}
fn main()->u64{return 42;}
"#;

pub const MATCH_SAFE: &str = r#"
enum Choice{Continue,Return}
#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(TestOp),Err(u64)}
fn pack(p:&mut TestPool,c:Choice)->Attempt{
 let pair:(u64,TestOp,TestOp)=(match c{Choice::Continue=>0,Choice::Return=>return Attempt::Err(7),},acquire(&mut p,11),acquire(&mut p,22));
 let (_,a,b)=pair;
 consume(b);
 return Attempt::Ok(a);
}
fn main()->u64{
 let mut p:TestPool=pool();
 let failed=pack(&mut p,Choice::Return);
 let mut n:u64=0;
 match failed{Attempt::Ok(o)=>{n=consume(o);},Attempt::Err(e)=>{n=e;},}
 let succeeded=pack(&mut p,Choice::Continue);
 match succeeded{Attempt::Ok(o)=>{return n+consume(o)+24+close_pool(p);},Attempt::Err(e)=>{return e+close_pool(p);},}
}
"#;

pub const MATCH_INFLIGHT: &str = r#"
enum Choice{Continue,Return}
#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(TestOp),Err(u64)}
fn bad(p:&mut TestPool,c:Choice)->Attempt{
 let pair:(TestOp,u64)=(acquire(&mut p,11),match c{Choice::Continue=>0,Choice::Return=>return Attempt::Err(7),});
 let (a,_)=pair;
 return Attempt::Ok(a);
}
fn main()->u64{return 42;}
"#;

pub const RAW_ENTRY: &str = "fn main()->(TestPool,TestOp){let mut p:TestPool=pool();let a:TestOp=acquire(&mut p,11);return (p,a);}";

pub fn negatives() -> Vec<String> {
    vec![
        PAIR.replace("let (a,inner)=pair;", "let (_,inner)=pair;").replace("consume(a)*100+", "").replace("consume(a)+", ""),
        PAIR.replace("let (a,inner)=pair;", "let duplicate=pair;let (a,inner)=pair;"),
        PAIR.replace("consume(a)*100+","").replace("consume(a)+",""),
        PAIR.replace("let (b,flag,_)=inner;", "let (b,flag,_)=inner;let duplicate=inner;"),
        RECEIVER.replace("#[noncopy]struct Cell<T>{value:T}", "#[copy]struct Cell<T>{value:T}"),
        format!("#[copy]struct Wrapper<T>{{payload:(T,T)}}fn invalid(x:Wrapper<TestOp>)->u64{{return 0;}}{PAIR}"),
        format!("fn invalid(x:(({}),TestOp))->u64{{return 0;}}fn main()->u64{{return 42;}}",(0..16).map(|_|"TestOp").collect::<Vec<_>>().join(",")),
        TRY_INFLIGHT.to_owned(),
        MATCH_INFLIGHT.to_owned(),
        RAW_ENTRY.to_owned(),
    ]
}

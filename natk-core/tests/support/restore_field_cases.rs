#[path="aggregate_owner_cases.rs"]
#[allow(dead_code)]
mod common;
pub use common::{source,registry};
pub const CELL:&str=r#"
#[noncopy]struct Cell<T>{value:T,stamp:u64}
impl<U> Cell<U>{pub fn replace(mut self,fresh:U,first:bool)->(Self,U){
 let old:U=self.value;
 self.stamp=0;
 if first{self.value=fresh;return (self,old);}
 else{self.value=fresh;return (self,old);}
}}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let cell:Cell<TestOp> = Cell{value:a,stamp:99};
 let (owner,old)=cell.replace(b,true);
 return consume(old)*100+consume(owner.value)+owner.stamp+close_pool(p);
}
"#;
pub const SWAP:&str=r#"
#[noncopy]struct Pair<T>{first:T,second:T}
impl<U> Pair<U>{pub fn swap(mut self)->Self{
 let old:U=self.first;
 self.first=self.second;
 self.second=old;
 return self;
}}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let pair:Pair<TestOp> = Pair{first:a,second:b};
 let result=pair.swap();
 return consume(result.first)*100+consume(result.second)+close_pool(p);
}
"#;
pub const JOIN:&str=r#"
#[noncopy]struct Cell<T>{value:T,stamp:u64}
impl<U> Cell<U>{pub fn replace(mut self,fresh:U,first:bool)->(Self,U){
 let old:U=self.value;
 if first{self.value=fresh;self.stamp=0;}
 else{self.stamp=0;self.value=fresh;}
 return (self,old);
}}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let cell:Cell<TestOp> = Cell{value:a,stamp:99};
 let (owner,old)=cell.replace(b,true);
 return consume(old)*100+consume(owner.value)+owner.stamp+close_pool(p);
}
"#;
pub const NESTED_SWAP:&str=r#"
#[noncopy]struct Cell<T>{value:T,stamp:bool}
#[noncopy]struct Pair<T>{first:Cell<T>,second:Cell<T>}
impl<U> Pair<U>{pub fn swap(mut self)->Self{
 let old:Cell<U> = self.first;
 self.first=self.second;
 self.second=old;
 return self;
}}
fn bonus(x:bool,y:bool)->u64{if x&&!y{return 0;}return 1;}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let x:Cell<TestOp> = Cell{value:a,stamp:false};
 let y:Cell<TestOp> = Cell{value:b,stamp:true};
 let pair:Pair<TestOp> = Pair{first:x,second:y};
 let result=pair.swap();
 let lhs=result.first;
 let rhs=result.second;
 let extra:u64=bonus(lhs.stamp,rhs.stamp);
 return consume(lhs.value)*100+consume(rhs.value)+extra+close_pool(p);
}
"#;
pub const OPTION_TAKE:&str=r#"
#[noncopy]enum Maybe<T>{None,Some(T)}
#[noncopy]struct Cell<T>{value:Maybe<T>,stamp:u64}
impl<U> Cell<U>{
 pub fn take(mut self)->(Self,Maybe<U>){
  let old:Maybe<U> = self.value;
  self.value=Maybe::None;
  return (self,old);
 }
 pub fn pop(self)->(Self,Maybe<U>){return self.take();}
}
fn finish(c:Cell<TestOp>,old:Maybe<TestOp>,b:TestOp)->u64{
 let mut score:u64=0;
 match c.value{Maybe::None=>{score=0;},Maybe::Some(extra)=>{score=consume(extra)+10000;},}
 match old{Maybe::None=>{return score+consume(b)+10000;},Maybe::Some(a)=>{return score+consume(a)*100+consume(b);},}
}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let cell:Cell<TestOp> = Cell{value:Maybe::Some(a),stamp:0};
 let (owner,old)=cell.pop();
 return finish(owner,old,b)+close_pool(p);
}
"#;
pub const TRY_LOSS:&str=r#"
#[noncopy]struct Cell<T>{value:T,stamp:u64}
#[try(Ok,Err)]#[noncopy]enum Attempt{Ok(TestOp),Err(u64)}
fn fail(op:TestOp)->Attempt{consume(op);return Attempt::Err(7);}
fn bad(initial:Cell<TestOp>,fresh:TestOp)->Attempt{
 let mut cell=initial;
 let old:TestOp=cell.value;
 cell.value=fail(fresh)?;
 consume(cell.value);
 return Attempt::Ok(old);
}
fn main()->u64{return 42;}
"#;
pub const RHS_OWNER_LOSS:&str=r#"
#[noncopy]struct Cell<T>{value:T,stamp:u64}
fn consume_cell(c:Cell<TestOp>)->u64{return consume(c.value);}
fn bad(initial:Cell<TestOp>)->Cell<TestOp>{
 let mut cell=initial;
 cell.stamp=consume_cell(cell);
 return cell;
}
fn main()->u64{return 42;}
"#;
pub fn positives()->Vec<(String,u64)>{
 vec![(CELL.to_owned(),1122),(CELL.replace("replace(b,true)","replace(b,false)"),1122),(SWAP.to_owned(),2211),(JOIN.to_owned(),1122),(JOIN.replace("replace(b,true)","replace(b,false)"),1122),(NESTED_SWAP.to_owned(),2211),(OPTION_TAKE.to_owned(),1122)]
}
pub fn negatives()->Vec<String>{
 vec![
  CELL.replace("let old:U=self.value;","self.value=fresh;let old:U=self.value;"),
  CELL.replace("self.value=fresh;return (self,old);","self.value=fresh;self.value=old;return (self,old);"),
  CELL.replace("mut self","self"),
  CELL.replace("self.value=fresh;return (self,old);","return (self,old);"),
  CELL.replace("self.value=fresh;return (self,old);","self.value=self.value;return (self,old);"),
  CELL.replace("else{self.value=fresh;return (self,old);}","else{return (self,old);}"),
  SWAP.replace("self.first=self.second;","self.first=old;self.first=self.second;"),
  SWAP.replace("self.second=old;",""),
  CELL.replace("let old:U=self.value;","let old:U=self.value;let dup:U=self.value;"),
  CELL.replace("self.value=fresh;return (self,old);","self.value=self.value;return (self,fresh);"),
  JOIN.replace("else{self.stamp=0;self.value=fresh;}","else{self.stamp=0;consume(fresh);}"),
  TRY_LOSS.to_owned(),
  RHS_OWNER_LOSS.to_owned(),
 ]
}


pub const FOREIGN_MODULES:&[natk_core::SourceModule<'static>]=&[natk_core::SourceModule{
 path:"model",source:"pub resource R;#[noncopy]pub struct Cell<T>{value:T,pub stamp:u64}pub fn pass(r:R)->Cell<R>{return Cell{value:r,stamp:42};}",
}];
pub const FOREIGN_RESTORE:&str="use model::Cell;use model::R;fn bad(initial:Cell<R>,fresh:R)->Cell<R>{let mut x=initial;x.value=fresh;return x;}fn main()->u64{return 42;}";

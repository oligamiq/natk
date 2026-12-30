#[path="aggregate_owner_cases.rs"]#[allow(dead_code)]mod common;
pub use common::{source,registry};

// Actual resource transfer, not an implementation of reserve/allocation.
// Both terminal Result paths return the same M and separately owned held field.
pub const INSERT:&str=r#"#[noncopy]enum Maybe<T>{None,Some(T)}
#[noncopy]enum Result<S,E>{Ok(S),Err(E)}
#[noncopy]struct Container<T,M>{memory:M,held:T,extra:Maybe<T>}
fn check<M>(memory:M,ok:bool)->(M,bool){return(memory,ok);}
impl<U,N> Container<U,N>{pub fn try_insert(mut self,allowed:bool,other:U)->(Self,Result<(),U>){
 let (memory,ok)=check<N>(self.memory,allowed);
 self.memory=memory;
 if !ok{return (self,Result::Err(other));}
 let old:Maybe<U> = self.extra;
 match old{
  Maybe::Some(previous)=>{self.extra=Maybe::Some(previous);return (self,Result::Err(other));},
  Maybe::None=>{self.extra=Maybe::Some(other);return (self,Result::Ok(()));},
 }
}}
fn finish(owner:Container<TestOp,TestPool>,result:Result<(),TestOp>)->u64{
 let n:u64=match result{
  Result::Ok(unit)=>match owner.extra{Maybe::Some(other)=>consume(other),Maybe::None=>10000000,},
  Result::Err(other)=>match owner.extra{Maybe::None=>100000+consume(other),Maybe::Some(previous)=>consume(previous)+consume(other)+10000000,},
 };
 return consume(owner.held)*100+n+close_pool(owner.memory);
}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let x:Container<TestOp,TestPool> = Container{memory:p,held:a,extra:Maybe::None};
 let (owner,result)=x.try_insert(false,b);
 return finish(owner,result);
}
"#;

pub fn positives()->Vec<(String,u64)>{
 vec![(INSERT.to_owned(),101122),(INSERT.replace("try_insert(false,b)","try_insert(true,b)"),1122)]
}
pub fn negatives()->Vec<(String,&'static str)>{
 vec![
  (INSERT.replace(r#" self.memory=memory;
 if !ok{return (self,Result::Err(other));}"#,r#" if !ok{return (self,Result::Err(other));}
 self.memory=memory;"#),"whole use of partially moved owner"),
  (INSERT.replace("self.extra=Maybe::Some(other);return (self,Result::Ok(()));","self.held=other;self.extra=Maybe::None;return (self,Result::Ok(()));"),"cannot overwrite a live nonCopy product field"),
  (INSERT.replace("if !ok{return (self,Result::Err(other));}","if !ok{return (self,Result::Ok(()));}"),"live nonCopy owner with MustSettle task obligation"),
  (INSERT.replace("Maybe::Some(other);return (self,Result::Ok(()));","Maybe::Some(other);return (self,Result::Err(other));"),"use of moved or currently transferred owner"),
  (INSERT.replace("self.extra=Maybe::Some(previous);return (self,Result::Err(other));","return (self,Result::Err(previous));"),"whole use of partially moved owner"),
 ]
}

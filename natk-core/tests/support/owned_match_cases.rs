#[path="aggregate_owner_cases.rs"]#[allow(dead_code)]mod common;
pub use common::{source,registry};

pub const REPLACE:&str=r#"
#[noncopy]enum Maybe<T>{None,Some(T)}
#[noncopy]enum Ends<T>{Empty,NonEmpty{head:T,tail:u64}}
#[noncopy]struct Linked<T>{ends:Ends<T>}
impl<U> Linked<U>{pub fn exchange(mut self,next:Maybe<U>)->(Self,Ends<U>){
 let old:Ends<U> = self.ends;
 self.ends=match next{Maybe::None=>Ends::Empty,Maybe::Some(head)=>Ends::NonEmpty{tail:0,head:head},};
 return (self,old);
}}
fn finish(x:Ends<TestOp>)->u64{
 match x{Ends::Empty=>{return 0;},Ends::NonEmpty{head,tail:_}=>{return consume(head);},}
}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let x:Linked<TestOp> = Linked{ends:Ends::NonEmpty{head:a,tail:0}};
 let next:Maybe<TestOp> = Maybe::Some(b);
 let (owner,old)=x.exchange(next);
 return finish(old)*100+finish(owner.ends)+close_pool(p);
}
"#;
pub const TERMINAL:&str=r#"
enum Gate{Yield,Return}
#[noncopy]enum Maybe<T>{None,Some(T)}
fn choose(p:&mut TestPool,g:Gate)->Maybe<TestOp>{
 let x:TestOp=match g{Gate::Yield=>acquire(&mut p,11),Gate::Return=>return Maybe::None,};
 return Maybe::Some(x);
}
fn finish(x:Maybe<TestOp>)->u64{match x{Maybe::None=>{return 0;},Maybe::Some(o)=>{return consume(o);},}}
fn main()->u64{
 let mut p:TestPool=pool();
 let a=choose(&mut p,Gate::Return);
 let mut n:u64=finish(a);
 let b=choose(&mut p,Gate::Yield);
 let c=acquire(&mut p,22);
 return n+finish(b)*100+consume(c)+close_pool(p);
}
"#;
pub const KNOWN_TERMINAL:&str=r#"
enum Gate{Yield,Return}
#[noncopy]enum Maybe<T>{None,Some(T)}
fn immediate(p:&mut TestPool)->Maybe<TestOp>{
 let x:TestOp=match Gate::Return{Gate::Yield=>acquire(&mut p,99),Gate::Return=>return Maybe::None,};
 return Maybe::Some(x);
}
fn known_yield(p:&mut TestPool)->Maybe<TestOp>{
 let x:TestOp=match Gate::Yield{Gate::Yield=>acquire(&mut p,11),Gate::Return=>return Maybe::None,};
 return Maybe::Some(x);
}
fn finish(x:Maybe<TestOp>)->u64{match x{Maybe::None=>{return 0;},Maybe::Some(o)=>{return consume(o);},}}
fn main()->u64{
 let mut p:TestPool=pool();
 let a=immediate(&mut p);
 let mut n:u64=finish(a);
 let b=known_yield(&mut p);
 let c=acquire(&mut p,22);
 return n+finish(b)*100+consume(c)+close_pool(p);
}
"#;
pub const NESTED:&str=r#"
enum Gate{A,B}
fn pick(p:&mut TestPool,g:Gate)->(TestOp,TestOp){
 return (acquire(&mut p,11),match g{
  Gate::A=>match g{Gate::A=>acquire(&mut p,22),Gate::B=>acquire(&mut p,23),},
  Gate::B=>acquire(&mut p,24),
 });
}
fn main()->u64{
 let mut p:TestPool=pool();
 let (a,b)=pick(&mut p,Gate::A);
 return consume(a)*100+consume(b)+close_pool(p);
}
"#;
pub const NAMED:&str=r#"
#[noncopy]enum Choice<T>{Pair{a:T,b:T},One(T)}
fn choose(x:Choice<TestOp>)->TestOp{
 return match x{Choice::Pair{b,a}=>return finish_pair(a,b),Choice::One(v)=>v,};
}
fn finish_pair(a:TestOp,b:TestOp)->TestOp{consume(b);return a;}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let x:Choice<TestOp> = Choice::Pair{b:b,a:a};
 return consume(choose(x))*100+22+close_pool(p);
}
"#;
pub const INFLIGHT:&str=r#"
enum Gate{Yield,Return}
#[try(Ok,Err)]#[noncopy]enum Attempt{Ok((TestOp,TestOp)),Err(u64)}
fn bad(p:&mut TestPool,g:Gate)->Attempt{
 let pair:(TestOp,TestOp)=(acquire(&mut p,11),match g{Gate::Yield=>acquire(&mut p,22),Gate::Return=>return Attempt::Err(7),});
 return Attempt::Ok(pair);
}
fn main()->u64{return 42;}
"#;
pub const JOIN_BAD:&str=r#"
enum Gate{A,B}
fn bad(p:&mut TestPool,x:TestOp,g:Gate)->(TestOp,TestOp){
 let y:TestOp=match g{Gate::A=>x,Gate::B=>acquire(&mut p,11),};
 return (y,x);
}
fn main()->u64{return 42;}
"#;
pub const DISCARD_BAD:&str=r#"
enum Gate{A,B}
fn bad(x:TestOp,g:Gate)->u64{
 (match g{Gate::A=>x,Gate::B=>x,});
 return 42;
}
fn main()->u64{return 42;}
"#;
pub const TRY_BAD:&str=r#"
enum Gate{A,B}
#[try(Ok,Err)]#[noncopy]enum Attempt{Ok((TestOp,TestOp)),Err(u64)}
fn fail()->Attempt{return Attempt::Err(7);}
fn bad(p:&mut TestPool,g:Gate)->Attempt{
 let outer:TestOp=acquire(&mut p,11);
 let pair:(TestOp,TestOp)=match g{Gate::A=>(outer,acquire(&mut p,22)),Gate::B=>fail()?,};
 return Attempt::Ok(pair);
}
fn main()->u64{return 42;}
"#;
pub fn positives()->Vec<(String,u64)>{
 vec![
 (REPLACE.to_owned(),1122),
 (REPLACE.replace("Maybe::Some(b);","Maybe::None;").replace("finish(owner.ends)+","finish(owner.ends)+consume(b)+"),1122),
 (TERMINAL.to_owned(),1122),(KNOWN_TERMINAL.to_owned(),1122),(NESTED.to_owned(),1122),(NAMED.to_owned(),1122)
 ]
}
pub fn negatives()->Vec<String>{
 vec![
 REPLACE.replace("self.ends=match next","let unused:Ends<U> = match next"),
 REPLACE.replace("Maybe::Some(head)=>Ends::NonEmpty{tail:0,head:head},",""),
 REPLACE.replace("Maybe::Some(head)=>Ends::NonEmpty{tail:0,head:head},","Maybe::None=>Ends::Empty,"),
 REPLACE.replace("Maybe::Some(head)=>Ends::NonEmpty{tail:0,head:head},","Maybe::Some(head)=>Ends::Empty,"),
 REPLACE.replace("Maybe::Some(head)=>Ends::NonEmpty{tail:0,head:head},","Maybe::Some(head)=>Maybe::Some(head),"),
 NAMED.replace("return finish_pair(a,b)","return a"),
 NAMED.replace("Choice::Pair{b,a}","Choice::Pair{b:_,a}").replace("return finish_pair(a,b)","return a"),
 INFLIGHT.to_owned(),JOIN_BAD.to_owned(),DISCARD_BAD.to_owned(),TRY_BAD.to_owned(),
 TERMINAL.replace("Gate::Return=>return Maybe::None","Gate::Return=>return Maybe::Some(acquire(&mut p,22)),Gate::Yield=>acquire(&mut p,33)"),
 REPLACE.replace("return (self,old);","return (self,self.ends);"),
 ]
}


pub const PURE:&str=r#"
resource R;
enum Gate{Yield,Return}
#[noncopy]enum Ticket{A,B}
fn known(x:R)->R{let y:R=match Gate::Return{Gate::Yield=>x,Gate::Return=>return x,};return y;}
fn dynamic(x:R,g:Gate)->R{return match g{Gate::Yield=>x,Gate::Return=>x,};}
fn select(g:Gate)->Ticket{
 let t:Ticket=match g{Gate::Yield=>Ticket::A,Gate::Return=>return Ticket::B,};
 return t;
}
fn immediate()->Ticket{
 let t:Ticket=match Gate::Return{Gate::Yield=>Ticket::A,Gate::Return=>return Ticket::B,};
 return t;
}
fn pick(t:Ticket)->u64{match t{Ticket::A=>{return 11;},Ticket::B=>{return 31;},}}
fn dynamic_ticket(t:Ticket,g:Gate)->Ticket{return match g{Gate::Yield=>t,Gate::Return=>t,};}
fn main()->u64{return pick(dynamic_ticket(select(Gate::Yield),Gate::Yield))+pick(immediate());}
"#;


// Inspect the actually called dynamic_ticket(Ticket,Gate)->Ticket. Both
// typed yield edges initialize the same private two-lane result slot
// immediately before branch-to-join; no other write/pre-join load.
pub fn assert_physical_owned_result_slot(wasm:&[u8]){
 use wasmparser::{Parser,Payload,ValType::I64,Operator};
 let mut types=Vec::new();let mut funcs=Vec::new();let mut idx=0usize;let mut found=0;
 for p in Parser::new(0).parse_all(wasm){
  match p.unwrap(){
   Payload::TypeSection(s)=>types.extend(s.into_iter_err_on_gc_types().map(Result::unwrap)),
   Payload::FunctionSection(s)=>funcs.extend(s.into_iter().map(Result::unwrap)),
   Payload::CodeSectionEntry(body)=>{
    let ty=&types[funcs[idx] as usize];idx+=1;
    if ty.params()!=[I64;4]||ty.results()!=[I64;2]{continue;}
    found+=1;
    let mut ops=body.get_operators_reader().unwrap();
    let mut prior_sets=Vec::new();let mut result_slot:Option<Vec<u32>>=None;let mut yields=0;
    let mut reads=Vec::new();let mut writes=Vec::new();let mut order=0usize;
    let mut last_yield=0usize;
    while !ops.eof(){
     let op=ops.read().unwrap();
     match op{
      Operator::LocalSet{local_index}=>{writes.push((local_index,order));prior_sets.push(local_index);},
      Operator::Br{relative_depth:1}=>{
       assert!(prior_sets.len()>=2,"actual yield follows two lane stores");
       let lanes=prior_sets[prior_sets.len()-2..].to_vec();
       assert_eq!(lanes[0],lanes[1]+1);
       if let Some(ref old)=result_slot{assert_eq!(*old,lanes);}else{result_slot=Some(lanes);}
       yields+=1;last_yield=order;prior_sets.clear();
      },
      Operator::LocalGet{local_index}=>{reads.push((local_index,order));prior_sets.clear();},
      _=>prior_sets.clear(),
     }
     order+=1;
    }
    let result=result_slot.expect("private result slot");
    assert_eq!(yields,2);
    for lane in result{
     assert_eq!(writes.iter().filter(|(local,_)|*local==lane).count(),2);
     let loads:Vec<_>=reads.iter().filter(|(local,_)|*local==lane).collect();
     assert_eq!(loads.len(),1);assert!(loads[0].1>last_yield);
    }
   },
   Payload::MemorySection(_)|Payload::GlobalSection(_)=>panic!("hidden guest owner storage"),
   _=>{},
  }
 }
 assert_eq!(found,1,"exact called dynamic Ticket owner/enum function ABI: {types:?} {funcs:?}");
}

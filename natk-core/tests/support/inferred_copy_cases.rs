#[path="aggregate_owner_cases.rs"]#[allow(dead_code)]mod common;
pub use common::{source,registry};
#[path="early_result_owner_cases.rs"]#[allow(dead_code,unused_imports)]mod early;

// Same declaration, distinct finalized concrete owner classes.
pub const COPY:&str=r#"
struct Wrapper<T>{inner:Cell<T>}
struct Cell<T>{value:T}
enum Maybe<T>{None,Some(T)}
enum Choice<T>{Empty,Named{item:T,stamp:u64}}
#[copy] enum Flag{On,Off}
enum Empty{Only}
fn flag(f:Flag)->u64{match f{Flag::On=>{return 0;},Flag::Off=>{return 1;},}}
fn empty(e:Empty)->u64{match e{Empty::Only=>{return 0;},}}
fn read(c:Wrapper<u64>)->u64{return c.inner.value;}
fn finish(m:Maybe<Wrapper<u64>>)->u64{match m{Maybe::None=>{return 0;},Maybe::Some(c)=>{return read(c);},}}
fn named(x:Choice<u64>)->u64{match x{Choice::Empty=>{return 0;},Choice::Named{item,stamp}=>{return item+stamp;},}}
fn main()->u64{
 let c:Cell<u64> = Cell{value:10};
 let w:Wrapper<u64> = Wrapper{inner:c};
 let m:Maybe<Wrapper<u64>> = Maybe::Some(w);
 let e:Maybe<Wrapper<u64>> = Maybe::None;
 let n:Choice<u64> = Choice::Named{item:1,stamp:0};
 let f:Flag=Flag::On;let z:Empty=Empty::Only;
 return finish(m)+finish(m)+read(w)+c.value+finish(e)+finish(e)+named(n)+named(n)+flag(f)+flag(f)+empty(z)+empty(z);
}
"#;
pub const OWNER:&str=r#"
struct Cell<T>{value:T}
struct Wrapper<T>{inner:Cell<T>}
enum Maybe<T>{None,Some(T)}
enum Choice<T>{Empty,Named{item:T,stamp:u64}}
fn take_cell(c:Wrapper<TestOp>)->u64{let inner:Cell<TestOp> = c.inner;return consume(inner.value);}
fn finish(m:Maybe<Wrapper<TestOp>>)->u64{match m{Maybe::None=>{return 0;},Maybe::Some(c)=>{return take_cell(c);},}}
fn named(x:Choice<TestOp>)->u64{match x{Choice::Empty=>{return 0;},Choice::Named{item,stamp}=>{return consume(item)+stamp;},}}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let plain:Cell<u64> = Cell{value:0};
 let c:Cell<TestOp> = Cell{value:a};
 let w:Wrapper<TestOp> = Wrapper{inner:c};
 let m:Maybe<Wrapper<TestOp>> = Maybe::Some(w);
 let e:Maybe<Wrapper<TestOp>> = Maybe::None;
 let n:Choice<TestOp> = Choice::Named{item:b,stamp:0};
 return plain.value+plain.value+finish(m)*100+finish(e)+named(n)+close_pool(p);
}
"#;
pub const MIXED:&str=r#"
struct Stamp{value:u64}
enum Mixed<T>{Empty,Stamp(Stamp),Owned(T)}
fn finish(x:Mixed<TestOp>)->u64{match x{
 Mixed::Empty=>{return 0;},
 Mixed::Stamp(s)=>{return s.value+s.value;},
 Mixed::Owned(o)=>{return consume(o);},
}}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,22);
 let b:TestOp=acquire(&mut p,11);
 let m:Mixed<TestOp> = Mixed::Owned(a);
 let e:Mixed<TestOp> = Mixed::Empty;
 let s:Mixed<TestOp> = Mixed::Stamp(Stamp{value:2});
 return consume(b)*100+finish(m)+finish(e)+finish(s)+close_pool(p);
}
"#;
pub const EFFECT:&str=r#"
resource R;
enum E{Owned{r:R,stamp:u64}}
fn forward(x:E)->E{match x{E::Owned{r,stamp}=>{return E::Owned{r:r,stamp:stamp};},}}
fn main()->u64{return 42;}
"#;
pub fn positives()->Vec<(String,u64)>{
 let mut v=vec![(OWNER.to_owned(),1122),(MIXED.to_owned(),1126)];
 v.extend(early::positives().into_iter().map(|(body,expected)|(body.replace("#[noncopy]",""),expected)));
 v
}
pub const EXPLICIT_EMPTY_OWNER_BAD:&str=" #[noncopy]enum E{Empty} fn take(x:E)->u64{match x{E::Empty=>{return 0;},}}fn main()->u64{let e:E=E::Empty;return take(e)+take(e);}";
pub const CONTRADICTORY_ATTR_BAD:&str="#[copy]#[noncopy]enum E{Empty}fn main()->u64{return 42;}";
pub const DUPLICATE_ATTR_BAD:&str="#[copy]#[copy]enum E{Empty}fn main()->u64{return 42;}";
pub fn negatives()->Vec<(String,&'static str)>{
 vec![
 (OWNER.replace("struct Cell<T>","#[copy]struct Cell<T>"),"nonCopy"),
 (OWNER.replace("enum Maybe<T>","#[copy]enum Maybe<T>"),"nonCopy"),
 (OWNER.replace("finish(m)*100","finish(m)*100+finish(m)"),"moved"),
 (OWNER.replace("+named(n)",""),"MustSettle"),
 (OWNER.replace("finish(e)+",""),"nonCopy"),
 (OWNER.replace("consume(inner.value)","consume(inner.value)+consume(inner.value)"),"moved"),
 ]
}

pub const EFFECT_COPY_TRY:&str=r#"
resource Cap;
#[try(Good,Bad)] enum Open{Bad(u64),Good(Cap)}
#[copy] #[try(Good,Bad)] enum Result{Bad(u64),Good}
#[host(stdout_open)] extern fn get()->Open;
fn portion(offset:u64,total:u64)->u64{
 if offset>=5{return 0;}if offset>=4{return 1;}return 2;
}
#[host(stdout_transfer,portion)] extern async fn transfer(out:Cap,text:str16)->Result;
async fn main()->Result{let cap=get()?;return await transfer(cap,"abcde");}
"#;
pub fn invalid_effect_copy_try()->String{
 EFFECT_COPY_TRY.replace("#[try(Good,Bad)] enum Open","#[copy] #[try(Good,Bad)] enum Open")
}

pub const EFFECT_STRUCT:&str="resource R;struct Cell{value:R}fn forward(x:Cell)->Cell{return x;}fn main()->u64{return 42;}";
pub const RETURN_OWNER_BAD:&str="struct Returned{pool:TestPool,op:TestOp}fn main()->Returned{let mut p:TestPool=pool();let o:TestOp=acquire(&mut p,11);return Returned{pool:p,op:o};}";
pub const IMPORTED:&str=r#"
use model::Cell;
use model::make;
use model::take as extract;
struct Secret{v:u64}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let c:Cell<TestOp> = make<TestOp>(a);
 let d:Cell<u64> = make<u64>(0);
 let s:Secret=Secret{v:0};
 return consume(extract<TestOp>(c))*100+consume(b)+extract<u64>(d)+extract<u64>(d)+s.v+close_pool(p);
}
"#;
pub const IMPORTED_PRIVATE_BAD:&str="use model::Secret;fn main()->u64{return 42;}";
pub fn imported_registry()->Vec<natk_core::SourceModule<'static>>{
 let mut m=registry();
 m.push(natk_core::SourceModule{path:"model",source:"pub struct Cell<T>{value:T}struct Secret{v:u64}pub fn make<T>(v:T)->Cell<T>{return Cell{value:v};}pub fn take<T>(c:Cell<T>)->T{return c.value;}"});
 m
}

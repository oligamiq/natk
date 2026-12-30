pub const MODULES: &[natk_core::SourceModule<'static>] = &[natk_core::SourceModule {
    path: "model",
    source: r#"
      #[copy] pub struct Secret{hidden:u64,pub shown:u64}
      impl Secret{
        pub fn new(hidden:u64,shown:u64)->Self{return Self{hidden:hidden,shown:shown};}
        pub fn reveal(x:Self)->u64{return x.hidden;}
      }
      pub fn bump(x:Secret)->Secret{let mut v=x;v.hidden=v.hidden+1;return v;}
      #[copy] pub struct Box<T>{hidden:T,pub stamp:u64}
      pub fn make<T>(x:T)->Box<T>{return Box{hidden:x,stamp:7};}
      pub fn reveal<T>(x:Box<T>)->T{return x.hidden;}
      pub resource R;
      #[noncopy] pub struct Owned{hidden:R,pub stamp:u64}
      pub fn owner_roundtrip(x:Owned)->Owned{let stamp=x.stamp;let h=x.hidden;return Owned{hidden:h,stamp:stamp};}
      pub fn extract(x:Owned)->R{return x.hidden;}
      pub enum PublicVariant{Named{x:u64,y:bool},Empty}
      enum Hidden{Named{x:u64},Empty}
      pub fn hidden_variant()->Hidden{return Hidden::Named{x:42};}
      "#,
}];
pub const VALID: &[&str] = &[
    "use model::Secret as S;use model::bump;fn main()->u64{let v=bump(S::new(35,6));return S::reveal(v)+v.shown;}",
    "use model::Secret as S;fn main()->u64{let mut v=S::new(35,0);v.shown=7;return S::reveal(v)+v.shown;}",
    "use model::Box as B;use model::make;use model::reveal;fn main()->u64{let a:B<u64> = make<u64>(35);return reveal<u64>(a)+a.stamp;}",
    "use model::PublicVariant as E;fn main()->u64{let v:E=E::Named{x:42,y:true};match v{E::Named{x,y}=>{if y{return x;}return 0;},E::Empty=>{return 0;},}}",
    "use model::hidden_variant;fn main()->u64{match hidden_variant(){Named{x}=>{return x;},Empty=>{return 0;},}}",
    "use model::Owned;use model::owner_roundtrip;use model::R;use model::extract;fn pass(x:Owned)->R{return extract(owner_roundtrip(x));}fn main()->u64{return 42;}",
];
pub const INVALID: &[&str] = &[
    "use model::Secret as S;fn main()->u64{let v=S::new(42,0);return v.hidden;}",
    "use model::Secret as S;fn main()->u64{return S::new(42,0).hidden;}",
    "use model::Secret as S;fn main()->u64{let v:S=S{shown:42,hidden:0};return v.shown;}",
    "use model::Secret as S;fn main()->u64{let mut v=S::new(42,0);v.hidden=7;return S::reveal(v);}",
    "use model::Secret as S;fn main()->u64{let v=S::new(42,0);if false{return v.hidden;}return 42;}",
    "use model::Box as B;use model::make;fn external<T>(x:B<T>)->T{return x.hidden;}fn main()->u64{return external<u64>(make<u64>(42));}",
    "use model::Box as B;fn main()->u64{let v:B<u64> = B{hidden:42,stamp:0};return v.stamp;}",
    "use model::Owned;use model::R;fn bad(x:Owned)->R{return x.hidden;}fn main()->u64{return 42;}",
    "use model::Secret as S;enum Gate{Run,Stop}fn main()->u64{let x=S::new(42,0);let g:Gate=Gate::Run;return match g{Gate::Run=>x.hidden,Gate::Stop=>42,};}",
];
pub const ASYNC_MODULES: &[natk_core::SourceModule<'static>] = &[natk_core::SourceModule {
    path: "model",
    source: r#"
      #[copy] pub struct Secret{hidden:u64,pub shown:u64}
      pub fn new(hidden:u64,shown:u64)->Secret{return Secret{hidden:hidden,shown:shown};}
      pub async fn read(x:Secret)->u64{let n=await test::pending_once(7);return x.hidden+n;}
      "#,
}];
pub const ASYNC_VALID: &str = "use model::new;use model::read;async fn main()->u64{let x=new(30,5);let n=await read(x);return n+x.shown;}";
pub const ASYNC_INVALID: &str = "use model::new;use model::read;async fn main()->u64{let x=new(30,5);let n=await read(x);return n+x.hidden;}";

// Tail transfer is a supported Native/Rust async path; every source unit's
// private fields must retain their own provenance through wrapper lowering
// and the resumed ordinary region, not inherit a caller's permissions.
pub const TAIL_ROOT: &str = "use model::choose;async fn main()->u64{return await choose(40);}";
pub const TAIL_MODEL: &str = r#"
use worker::leaf;
#[copy] pub struct Secret{hidden:u64,pub shown:u64}
pub async fn choose(n:u64)->u64{
    return await leaf((Secret{hidden:n,shown:1}).hidden+1);
}
"#;
pub const TAIL_WORKER: &str = r#"
#[copy] struct Local{secret:u64}
pub async fn leaf(n:u64)->u64{
    let ans=await test::pending_once(1);
    return (Local{secret:n}).secret+ans;
}
"#;
pub const TAIL_FOREIGN_WORKER: &str = r#"
use model::Secret;
pub async fn leaf(n:u64)->u64{
    let ans=await test::pending_once(1);
    return (Secret{hidden:n,shown:41}).shown+ans;
}
"#;
pub fn tail_registry(worker: &str) -> [natk_core::SourceModule<'_>; 2] {
    [
        natk_core::SourceModule {
            path: "model",
            source: TAIL_MODEL,
        },
        natk_core::SourceModule {
            path: "worker",
            source: worker,
        },
    ]
}

pub const NESTED_MODEL: &str = r#"
use worker::pause;
#[copy] pub struct Secret{hidden:u64,pub shown:u64}
pub fn make(hidden:u64,shown:u64)->Secret{return Secret{hidden:hidden,shown:shown};}
pub async fn read(x:Secret)->u64{let n=await pause(7);return x.hidden+n;}
"#;
pub const NESTED_WORKER: &str =
    "pub async fn pause(x:u64)->u64{let n=await test::pending_once(x);return n;}";
pub const NESTED_ROOT: &str = "use model::make;use model::read;async fn main()->u64{let x=make(30,5);let n=await read(x);return n+x.shown;}";
pub const NESTED_FOREIGN_WORKER: &str = "use model::make;pub async fn pause(x:u64)->u64{let a=make(x,0);let n=await test::pending_once(1);return a.hidden+n;}";

pub const REAL_OWNER_COMMON: &str = r#"
use std::task::test::TestPool;
use std::task::test::TestOp;
use std::task::test::PoolResult;
use std::task::test::OpResult;
use std::task::test::Closing;
use std::task::test::Completion;
use std::task::test::open;
use std::task::test::create;
use std::task::test::advance;
use std::task::test::observe;
use std::task::test::test_release;
use std::task::test::test_terminal;
use std::task::test::take;
use std::task::test::close;
fn pool()->TestPool{match open(){PoolResult::Ok(p)=>{return p;},PoolResult::Err(e)=>{return pool();},}}
fn acquire(p:&mut TestPool,v:u64)->TestOp{match create(&mut p,true,v){OpResult::Ok(o)=>{return o;},OpResult::Err(e)=>{return acquire(&mut p,v);},}}
fn consume(o:TestOp)->u64{let mut held:TestOp=o;let status:u64=advance(&mut held);if status==2{test_release(&mut held);test_terminal(&mut held);observe(&mut held);}match take(held){Completion::Value(v)=>{return v;},Completion::Cancelled=>{return 10000;},Completion::HostFailure=>{return 20000;},}}
fn close_pool(p:TestPool)->u64{match close(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return 1000000+close_pool(p);},}}
"#;
pub const REAL_OWNER_MODULE: &str = r#"
use std::task::test::TestOp;
#[noncopy] pub struct Held{hidden:TestOp,pub stamp:u64}
pub fn pack(op:TestOp)->Held{return Held{hidden:op,stamp:5};}
pub fn extract(x:Held)->TestOp{return x.hidden;}
"#;
pub const REAL_OWNER_ROOT: &str = "use model::pack;use model::extract;fn main()->u64{let mut p:TestPool=pool();let op:TestOp=acquire(&mut p,37);let x=pack(op);let stamp=x.stamp;return stamp+consume(extract(x))+close_pool(p);}";
pub fn owner_registry() -> Vec<natk_core::SourceModule<'static>> {
    let mut registry: Vec<_> = natk_core::STANDARD_MODULES
        .iter()
        .copied()
        .filter(|m| m.path == "std::task::test")
        .collect();
    registry.push(natk_core::SourceModule {
        path: "model",
        source: REAL_OWNER_MODULE,
    });
    registry
}

pub const SAME_NAMED_MODEL: &str = r#"
#[copy]pub struct Vault{hidden:u64,pub shown:u64}
pub fn make(x:u64)->Vault{return Vault{hidden:x,shown:2};}
"#;
pub const SAME_NAMED_OTHER: &str = r#"
use model::make as foreign;
#[copy]pub struct Vault{hidden:u64,pub shown:u64}
pub fn verify()->u64{
    let local:Vault=Vault{hidden:40,shown:0};
    let v=foreign(0);
    return local.hidden+v.shown;
}
"#;
pub const SAME_NAMED_ROOT: &str = "use other::verify;fn main()->u64{return verify();}";
pub fn same_named_registry(other: &str) -> [natk_core::SourceModule<'_>; 2] {
    [
        natk_core::SourceModule {
            path: "model",
            source: SAME_NAMED_MODEL,
        },
        natk_core::SourceModule {
            path: "other",
            source: other,
        },
    ]
}

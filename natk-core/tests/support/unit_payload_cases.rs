pub const VALID: &[&str] = &[
    r#"
    enum Result<T,E>{Ok(T),Err(E)}
    fn make(flag:bool)->Result<(),(u64,bool)>{if flag{return Ok(());}return Err((42,true));}
    fn main()->u64{
        let r:Result<(),(u64,bool)> = make(false);
        match r{Ok(_)=>{return 0;},Err(p)=>{let (x,b)=p;if b{return x;}return 0;},}
    }
    "#,
    r#"
    enum Result<T,E>{Ok(T),Err(E)}
    fn consume(u:())->u64{return 42;}
    fn make()->Result<(),u64>{return Ok(());}
    fn main()->u64{match make(){Ok(u)=>{return consume(u);},Err(n)=>{return n;},}}
    "#,
    r#"
    fn make()->((),(u64,bool),u64){return ((),(35,true),7);}
    fn main()->u64{let (_,p,n)=make();let (x,f)=p;if f{return x+n;}return 0;}
    "#,
    r#"
    #[try(Ok,Err)] enum Result<T,E>{Ok(T),Err(E)}
    fn make()->Result<(),u64>{return Ok(());}
    fn outer()->Result<(),u64>{let u:()=make()?;return Ok(u);}
    fn main()->u64{match outer(){Ok(_)=>{return 42;},Err(n)=>{return n;},}}
    "#,
    r#"
    fn one()->((),){return ((),);}
    fn main()->u64{let (u,)=one();return 42;}
    "#,
    r#"
    fn id<T>(x:T)->T{return x;}
    fn main()->u64{let u:()=id<()>(());return 42;}
    "#,
];
pub const INVALID: &[&str] = &[
    "enum Result<T,E>{Ok(T),Err(E)} fn make()->Result<(),u64>{return Ok;} fn main()->u64{return 0;}",
    "enum Result<T,E>{Ok(T),Err(E)} fn make()->Result<(),u64>{return Ok();} fn main()->u64{return 0;}",
    "enum Result{Ok,Err(u64)} fn make()->Result{return Ok(());} fn main()->u64{return 0;}",
    "enum Result<T,E>{Ok(T),Err(E)} fn make()->Result<(),u64>{return Ok(());} fn main()->u64{match make(){Ok=>{return 42;},Err(n)=>{return n;},}}",
    "enum Result{Ok,Err(u64)} fn make()->Result{return Ok;} fn main()->u64{match make(){Ok(_)=>{return 42;},Err(n)=>{return n;},}}",
    "fn one()->((),){return ();} fn main()->u64{return 0;}",
];

pub const HOST: &str = r#"
resource Provider;
resource Block;
#[noncopy] enum ProviderResult {Ok(Provider),Err(u64)}
#[noncopy] enum BlockResult {Ok(Block),Err(u64)}
#[noncopy] enum Closing {Closed,Busy(Provider)}
enum Word {Ok(u64),Err(u64)}
enum Status {Ok,Err(u64)}
#[host(provider_open)] extern fn open()->ProviderResult;
#[host(block_alloc)] extern fn allocate(p:&Provider,capacity:u64)->BlockResult;
#[host(block_len)] extern fn length(b:&Block)->u64;
#[host(block_get)] extern fn get(b:&Block,index:u64)->Word;
#[host(block_push)] extern fn push(b:&mut Block,v:u64)->Status;
#[host(block_set)] extern fn set(b:&mut Block,index:u64,v:u64)->Status;
#[host(block_close)] extern fn close(b:Block);
#[host(provider_close)] extern fn finish(p:Provider)->Closing;

fn main()->u64{return 42;}
"#;

pub const EFFECT: &str = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use std::io::input::byte;
enum Result<T,E>{Ok(T),Err(E)}
fn effect(i:&Input)->(){byte(&i,0);return ();}
fn wrapped(i:&Input)->Result<(),u64>{return Ok(effect(&i));}
fn main()->u64{
    match acquire(){
        Open::Ok(i)=>{
            let r:Result<(),u64> = wrapped(&i);
            release(i);
            match r{Ok(_)=>{return 42;},Err(e)=>{return e;},}
        },
        Open::Err(e)=>{return e;},
    }
}
"#;

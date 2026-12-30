pub const VALID: &[&str] = &[
    r#"
enum Result<T,E>{Ok(T),Err(E)}
fn choose(flag:bool)->Result<u64,u64>{if flag{return Ok(35);}return Err(11);}
fn run(flag:bool)->Result<u64,u64>{
    let slot=match choose(flag){Ok(slot)=>slot,Err(n)=>return Err(n),};
    return Ok(slot+7);
}
fn main()->u64{
    match run(false){Ok(_)=>{return 0;},Err(n)=>{if n!=11{return 0;}},}
    match run(true){Ok(n)=>{return n;},Err(_)=>{return 0;},}
}
"#,
    r#"
enum Ends{Empty,NonEmpty{head:u64,tail:u64}}
fn make()->Ends{return Ends::NonEmpty{tail:7,head:35};}
fn main()->u64{let x:u64=match make(){Ends::NonEmpty{tail,head}=>head+tail,Ends::Empty=>0,};return x;}
"#,
    r#"
#[copy] struct Pair{n:u64,b:bool}
enum E{A(Pair),B}
fn make()->E{return E::A(Pair{b:true,n:42});}
fn main()->u64{let p=match make(){E::A(v)=>v,E::B=>Pair{n:0,b:false},};if p.b{return p.n;}return 0;}
"#,
    r#"
enum E{A(u64),B}
fn main()->u64{return 7+(match E::A(35){E::A(n)=>n,E::B=>0});}
"#,
    r#"enum E{A(u64),B} fn main()->u64{let n=match E::A(35){E::A(x)=>match E::B{E::A(q)=>q,E::B=>x,},E::B=>0,};return n+7;}"#,
    r#"enum E{A(u64),B} fn main()->u64{let _=false;let n=match E::A(42){E::A(_)=>_,E::B=>0};return n;}"#,
    r#"enum E{A(u64),B} enum F{X{flag:bool},Y} fn main()->u64{let x:u64=123;let n=match E::A(35){E::A(x)=>match F::X{flag:true}{F::X{flag:x}=>match x{true=>42,false=>0},F::Y=>x+7},E::B=>x};return n;}"#,
];
pub const INVALID: &[&str] = &[
    "enum E{A,B} fn main()->u64{let n:u64=match E::A{E::A=>return 42,E::B=>return 0,};return n;}",
    r#"enum E{A(u64),B(u64)} #[noncopy] enum Owner{Held(u64)} fn consume(o:Owner)->u64{match o{Owner::Held(n)=>{return n;},}} fn sink(o:Owner,n:u64)->u64{return consume(o)+n;} fn main()->u64{return sink(Owner::Held(1),match E::B(42){E::A(x)=>x,E::B(x)=>return x,});}"#,
    "enum E{A(u64),B} fn main()->u64{let n=match E::A(1){E::A(x)=>x,};return n;}",
    "enum E{A(u64),B} fn main()->u64{let n=match E::A(1){E::A(x)=>x,E::A(y)=>y,E::B=>0,};return n;}",
    "enum E{A(u64),B} fn main()->u64{let n=match E::A(1){E::A(x)=>x,E::B=>false,};return n;}",
    "enum E{A(u64),B} fn main()->u64{let n=match E::A(1){E::A(x)=>x,E::B=>return false,};return n;}",
    "enum E{A(u64),B} enum Other{A(u64),B} fn main()->u64{let n=match E::A(1){Other::A(x)=>x,E::B=>0,};return n;}",
];
pub const EFFECT: &str = r#"
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use std::io::input::byte;
enum E{A(u64),B(u64)}
fn choose(i:&Input)->E{if byte(&i,0)==0{return E::B(42);}return E::A(35);}
fn run(i:&Input)->u64{
    let n:u64=match choose(&i){E::A(n)=>n,E::B(n)=>return n,};
    return n+7;
}
fn main()->u64{match acquire(){Open::Ok(i)=>{let n:u64=run(&i);release(i);return n;},Open::Err(e)=>{return e;},}}
"#;

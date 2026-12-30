pub const VALID: &[&str] = &[
    "enum E{A{x:u64}} fn main()->u64{let _:u64=42;let e:E=E::A{x:9};match e{E::A{x:_}=>{return _;},}}",
    r#"
    enum Ends<T>{Empty,NonEmpty{head:T,tail:u64}}
    fn make()->Ends<u64>{return Ends::NonEmpty{tail:7,head:35};}
    fn main()->u64{
        let e:Ends<u64> = make();
        match e{Ends::NonEmpty{tail,head}=>{return head+tail;},Ends::Empty=>{return 0;},}
    }
    "#,
    r#"
    enum E{Point{x:u64,y:bool},Empty}
    fn make()->E{return E::Point{y:true,x:42};}
    fn main()->u64{
        match make(){E::Point{y:flag,x}=>{if flag{return x;}return 0;},E::Empty=>{return 0;},}
    }
    "#,
    r#"
    #[copy] struct Pair<T,U>{first:T,second:U}
    enum E{A{pre:bool,p:Pair<u64,bool>,unit:(),tail:u64}}
    fn make()->E{return E::A{tail:7,unit:(),p:Pair{second:true,first:35},pre:false};}
    fn main()->u64{match make(){E::A{tail,p:inner,pre:_,unit:_}=>{if inner.second{return inner.first+tail;}return 0;},}}
    "#,
    r#"
    enum Ends<T>{Empty,NonEmpty{head:T,tail:u64}}
    enum Option<T>{None,Some(T)}
    #[try(Ok,Err)] enum Check{Ok(u64),Err(u64)}
    fn fail(n:u64)->Check{return Err(n);}
    fn order()->Check{
        let e:Ends<u64> = Ends::NonEmpty{tail:fail(42)?,head:fail(7)?};
        match e{Ends::NonEmpty{head,tail}=>{return Ok(head+tail);},Ends::Empty=>{return Ok(0);},}
    }
    fn make()->Option<Ends<u64>>{return Some(Ends::NonEmpty{tail:7,head:35});}
    fn main()->u64{
        match order(){Err(n)=>{if n!=42{return 0;}},Ok(_)=>{return 0;},}
        match make(){Some(e)=>{match e{Ends::NonEmpty{head,tail}=>{return head+tail;},Ends::Empty=>{return 0;},}},None=>{return 0;},}
    }
    "#,
];
pub const INVALID: &[&str] = &[
    "enum E{A{x:u64,x:u64}} fn main()->u64{return 0;}",
    "enum E{A{next:E}} fn main()->u64{return 0;}",
    "#[noncopy] enum E{A{x:u64}} fn main()->u64{return 0;}",
    "enum E{A{x:u64,y:u64}} fn make()->E{return E::A{x:1,x:2};} fn main()->u64{return 0;}",
    "enum E{A{x:u64,y:u64}} fn make()->E{return E::A{x:1};} fn main()->u64{return 0;}",
    "enum E{A{x:u64,y:u64}} fn make()->E{return E::A{x:1,z:2};} fn main()->u64{return 0;}",
    "enum E{A{x:u64,y:u64}} fn make()->E{return E::A((1,2));} fn main()->u64{return 0;}",
    "enum E{A{x:u64,y:u64}} fn make()->E{return E::A{x:1,y:2};} fn main()->u64{match make(){E::A(p)=>{return 0;},}}",
    "enum E{A{x:u64,y:u64}} fn make()->E{return E::A{x:1,y:2};} fn main()->u64{match make(){E::A{x}=>{return x;},}}",
    "enum E{A{x:u64,y:u64}} fn make()->E{return E::A{x:1,y:2};} fn main()->u64{match make(){E::A{x,x}=>{return x;},}}",
    "enum E{A{x:u64,y:u64}} fn make()->E{return E::A{x:1,y:2};} fn main()->u64{match make(){E::A{x:n,y:n}=>{return n;},}}",
    "enum E{A{x:u64,y:u64}} enum Other{A{x:u64,y:u64}} fn make()->E{return Other::A{x:1,y:2};} fn main()->u64{return 0;}",
    "#[copy] struct Pair{x:u64,y:u64} enum E{A(Pair)} fn main()->u64{let e:E=E::A{x:1,y:2};return 0;}",
];

pub const MODULE: &str = r#"
pub enum Ends<T>{Empty,NonEmpty{head:T,tail:u64}}
pub fn make()->Ends<u64>{return Ends::NonEmpty{tail:7,head:35};}
"#;
pub const ROOT: &str = r#"
use model::Ends as E;
use model::make;
fn main()->u64{let e:E<u64> = make();match e{E::NonEmpty{tail,head}=>{return head+tail;},E::Empty=>{return 0;},}}
"#;

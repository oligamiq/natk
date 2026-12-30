// These fixtures test independently observable logical field identity,
// flattened physical lanes, and left-to-right evaluation in actual code.
pub const COPY_CASES: &[&str] = &[
    r#"
    #[copy] struct Pair<T,U>{first:T,second:U}
    enum Option<T>{None,Some(T)}
    #[try(Ok,Err)] enum Check{Ok(u64),Err(u64)}
    fn fail(n:u64)->Check{return Err(n);}
    fn order()->Check{
        let p:Pair<u64,u64> = Pair{second:fail(42)?,first:fail(7)?};
        return Ok(p.first+p.second);
    }
    fn pair()->(Pair<u64,bool>,Option<Pair<u64,bool>>){
        return (Pair{second:true,first:0},Some(Pair{second:true,first:21}));
    }
    fn main()->u64{
        match order(){Err(n)=>{if n!=42{return 0;}},Ok(_)=>{return 0;},}
        let mut (p,o)=pair();
        p.first=21;
        match o{Some(q)=>{if p.second&&q.second{return p.first+q.first;}return 0;},None=>{return 0;},}
    }
    "#,
    r#"
    #[copy] struct Outer{pre:bool,p:Pair<u64,bool>,tail:u64}
    #[copy] struct Pair<T,U>{first:T,second:U}
    #[try(Ok,Err)] enum Check{Ok(u64),Err(u64)}
    fn fail(n:u64)->Check{return Err(n);}
    fn order()->Check{
        let o:Outer=Outer{tail:fail(42)?,p:Pair{second:true,first:fail(7)?},pre:false};
        return Ok(o.tail);
    }
    fn main()->u64{
        match order(){Err(n)=>{if n!=42{return 0;}},Ok(_)=>{return 0;},}
        let mut o:Outer=Outer{tail:7,pre:false,p:Pair{second:false,first:0}};
        o.p=Pair{second:true,first:35};
        if o.p.second{return o.p.first+o.tail;}return 0;
    }
    "#,
    r#"
    #[copy] struct Pair<T,U>{first:T,second:U}
    enum Option<T>{None,Some(T)}
    enum Result<T,E>{Ok(T),Err(E)}
    fn make()->Result<Option<Pair<u64,bool>>,u64>{return Ok(Some(Pair{second:true,first:42}));}
    fn main()->u64{
        let r:Result<Option<Pair<u64,bool>>,u64> = make();
        match r{Ok(o)=>{match o{Some(q)=>{if q.second{return q.first;}return 0;},None=>{return 0;},}},Err(e)=>{return e;},}
    }
    "#,
    r#"
    fn make()->((u64,bool),u64){return ((35,true),7);}
    fn main()->u64{let (p,n)=make();let (x,b)=p;if b{return x+n;}return 0;}
    "#,
    r#"
    enum Option<T>{None,Some(T)}
    #[copy] struct Wrap<T>{value:Option<T>,tail:u64}
    fn make()->Wrap<u64>{return Wrap{tail:7,value:Some(35)};}
    fn main()->u64{let w:Wrap<u64> = make();match w.value{Some(n)=>{return n+w.tail;},None=>{return 0;},}}
    "#,
];
pub const INVALID_CASES: &[&str] = &[
    "#[copy] struct Node{next:Node} fn main()->u64{return 0;}",
    "#[copy] struct Node<T>{next:Node<T>} fn f(n:Node<u64>)->u64{return 0;} fn main()->u64{return 0;}",
    "#[copy] struct A{b:B} #[copy] struct B{a:A} fn main()->u64{return 0;}",
    "#[copy] struct A{b:B} enum B{N,Some(A)} fn main()->u64{return 0;}",
    "#[copy] struct P{a:u64,b:u64,c:u64,d:u64,e:u64,f:u64,g:u64,h:u64,i:u64,j:u64,k:u64,l:u64,m:u64,n:u64,o:u64,p:u64} #[copy] struct Q{a:P,b:bool} fn main()->u64{return 0;}",
    "#[noncopy] enum Owned{A(u64)} #[copy] struct P{a:Owned} fn main()->u64{return 0;}",
];

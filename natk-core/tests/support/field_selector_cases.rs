pub const FIELDS: &str = r#"
#[copy]struct Pair{a:u64,b:u64}
#[copy]struct A{before:Pair,value:bool,end:u64}
#[copy]struct B{before:Pair,value:bool,end:u64}
#[copy]struct Box<T>{value:T}
fn main()->u64{
 let mut a:A=A{end:20,value:false,before:Pair{b:2,a:1}};
 let b:B=B{value:true,before:Pair{a:3,b:4},end:22};
 let flag:Box<bool> = Box{value:true};
 let zero:Box<u64> = Box{value:0};
 a.value=true;
 if a.value&&b.value&&flag.value{return a.end+b.end+zero.value;}
 return 0;
}
"#;
pub const BAD_SELECTORS: &[&str] = &[
    "fn main()->u64{return .value;}",
    "fn id(x:u64)->u64{return x;}fn main()->u64{return id(.value);}",
    "fn main()->u64{let x:u64=.value;return x;}",
    "fn main()->u64{if false{return .value;}return 42;}",
    "fn main()->u64{let x=(1,2);return x.value;}",
];

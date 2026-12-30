#[path = "field_privacy_cases.rs"]
#[allow(dead_code)]
mod existing;

pub const NESTED: &str = r#"
#[copy]struct Stamp{a:u64,b:u64}
#[noncopy]struct Cell<T>{stamp:u64,value:T}
#[noncopy]struct Bundle<T>{before:Stamp,inner:Cell<T>,other:T}
#[noncopy]struct Envelope<T>{payload:Bundle<T>}
fn relay<T>(x:Envelope<T>)->Envelope<T>{return x;}
fn main()->u64{
 let mut p:TestPool=pool();
 let a:TestOp=acquire(&mut p,11);
 let b:TestOp=acquire(&mut p,22);
 let pair_before:Bundle<TestOp> = Bundle{before:Stamp{a:0,b:0},inner:Cell{stamp:0,value:a},other:b};
 let envelope_before:Envelope<TestOp> = Envelope{payload:pair_before};
 let envelope=relay<TestOp>(envelope_before);
 let pair:Bundle<TestOp> = envelope.payload;
 let inner:Cell<TestOp> = pair.inner;
 return consume(inner.value)*100+consume(pair.other)+close_pool(p);
}
"#;
pub fn source(body: &str) -> String {
    format!("{}{}", existing::REAL_OWNER_COMMON, body)
}
pub fn registry() -> Vec<natk_core::SourceModule<'static>> {
    natk_core::STANDARD_MODULES.iter().copied().filter(|m| m.path=="std::task::test").collect()
}
pub fn negatives() -> Vec<String> {
    vec![
        NESTED.replace("#[noncopy]struct Envelope<T>", "#[copy]struct Envelope<T>"),
        NESTED.replace("consume(inner.value)*100", "consume(inner.value)*100+consume(inner.value)"),
        NESTED.replace("let inner:Cell<TestOp> = pair.inner;", "let again:Envelope<TestOp> = relay<TestOp>(envelope);let inner:Cell<TestOp> = pair.inner;"),
        NESTED.replace("+consume(pair.other)", ""),
        NESTED.replace("let inner:Cell<TestOp> = pair.inner;", "").replace("consume(inner.value)*100+", ""),
        NESTED.replace("let inner:Cell<TestOp> = pair.inner;", "let inner:Cell<TestOp> = pair.inner;let copied:Bundle<TestOp> = pair;"),
    ]
}

pub fn receiver_nested() -> String {
    NESTED
        .replace("fn relay<T>", "impl<U> Envelope<U>{pub fn unpack(self)->Bundle<U>{return self.payload;}}fn unpack_envelope(x:Envelope<TestOp>)->Bundle<TestOp>{return x.unpack();}fn relay<T>")
        .replace("let pair:Bundle<TestOp> = envelope.payload;", "let pair:Bundle<TestOp> = unpack_envelope(envelope);")
}

pub fn sum_nested() -> String {
    NESTED
        .replace("#[noncopy]struct Bundle<T>", "#[noncopy]enum Wrapped<T>{Owned(Cell<T>),Empty}#[noncopy]struct Bundle<T>")
        .replace("inner:Cell<T>", "inner:Wrapped<T>")
        .replace("inner:Cell{stamp:0,value:a}", "inner:Wrapped::Owned(Cell{stamp:0,value:a})")
        .replace("let inner:Cell<TestOp> = pair.inner;\n return consume(inner.value)*100+consume(pair.other)+close_pool(p);",
            "let inner:Wrapped<TestOp> = pair.inner;match inner{Wrapped::Owned(c)=>{return consume(c.value)*100+consume(pair.other)+close_pool(p);},Wrapped::Empty=>{return consume(pair.other)+close_pool(p);},}")
}

pub fn mixed_nested() -> String {
    NESTED
        .replace("Envelope<T>{payload:Bundle<T>}", "Envelope<T>{payload:Bundle<T>,pool:TestPool}")
        .replace("Envelope{payload:pair_before}", "Envelope{payload:pair_before,pool:p}")
        .replace("let pair:Bundle<TestOp> = envelope.payload;", "let pair:Bundle<TestOp> = envelope.payload;let restored_pool:TestPool=envelope.pool;")
        .replace("close_pool(p);", "close_pool(restored_pool);")
}

pub fn nested_width_overflow() -> String {
    let fields=(0..16).map(|i|format!("v{i}:u64")).collect::<Vec<_>>().join(",");
    let init=(0..16).map(|i|format!("v{i}:0")).collect::<Vec<_>>().join(",");
    NESTED.replace("Stamp{a:u64,b:u64}",&format!("Stamp{{{fields}}}"))
        .replace("Stamp{a:0,b:0}",&format!("Stamp{{{init}}}"))
}

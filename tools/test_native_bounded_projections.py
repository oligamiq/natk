#!/usr/bin/env python3
"""Real Native bounded ordinary signature projection acceptance and refusal."""
from pathlib import Path
import argparse
import subprocess
import tempfile
from test_native_trait_foundation import FIXTURES, invoke

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("command",type=Path)
    args=p.parse_args()
    base=(FIXTURES/"associated-projection.nk").read_text()
    modules=(("left","pub trait Select{type Item;fn select(x:Self)->Self::Item;}"),("right","pub trait Select{type Item;fn select(x:Self)->Self::Item;}"),("model","#[noncopy]pub enum Payload{Value(u64)}#[noncopy]pub enum Other{Value(u64)}"))
    shadow='trait A{type Item;fn select(x:Self)->Self::Item;}#[copy]struct Payload{v:u64}#[copy]struct Counter{v:u64}impl A for Counter{type Item=Payload;fn select(x:Self)->Payload{return Payload{v:x.v};}}fn read<Payload:A>(x:Payload)->Payload::Item{return Payload::select(x);}fn main()->u64{let x=Counter{v:42};let y=read<Counter>(x);return y.v;}'
    tuple_case='trait A{type Item;fn pair(x:Self,y:Self::Item)->(Self::Item,u64);}#[copy]struct Counter{v:u64}impl A for Counter{type Item=u64;fn pair(x:Self,y:u64)->(u64,u64){return(x.v,y);}}fn pair<T:A>(x:T,y:T::Item)->(T::Item,u64){return T::pair(x,y);}fn main()->u64{let x=Counter{v:40};let(a,b)=pair<Counter>(x,2);return a+b;}'
    multi='trait First{type Item;fn value(x:Self)->Self::Item;}trait Second{type Item;fn value(x:Self)->Self::Item;}#[copy]struct Counter{v:u64}impl First for Counter{type Item=u64;fn value(x:Self)->u64{return x.v;}}impl Second for Counter{type Item=bool;fn value(x:Self)->bool{return x.v==42;}}fn both<A:First,B:Second>(x:A,y:B)->(A::Item,B::Item){return(A::value(x),B::value(y));}fn main()->u64{let x=Counter{v:42};let(a,b)=both<Counter,Counter>(x,x);if b{return a;}return 0;}'
    alias='use left::Select as A;use right::Select as B;use model::Payload as Exact;use model::Other as Different;#[noncopy]enum Owner{Value(Exact)}impl A for Owner{type Item=Exact;fn select(x:Self)->Exact{match x{Owner::Value(v)=>{return v;},}}}impl B for Owner{type Item=Different;fn select(x:Self)->Different{match x{Owner::Value(v)=>{match v{Exact::Value(n)=>{return Different::Value(n+2);},}},}}}fn read<T:A>(x:T)->T::Item{return T::select(x);}fn relay<U>(x:U)->U::Item where U:A{return read<U>(x);}fn other<T:B>(x:T)->T::Item{return T::select(x);}fn main()->u64{let x=Owner::Value(Exact::Value(20));let p=relay<Owner>(x);let y=Owner::Value(Exact::Value(20));let q=other<Owner>(y);match p{Exact::Value(a)=>{match q{Different::Value(b)=>{return a+b;},}},}}'
    applied='#[copy]struct Box<T>{v:T}impl<U> Box<U>{fn make(v:U)->Self{return Self{v:v};}}fn build<V,P>(v:V)->P{return P::make(v);}trait A{type Item;fn get(x:Self)->Self::Item;}#[copy]struct Counter{v:u64}impl A for Counter{type Item=Box<u64>;fn get(x:Self)->Box<u64>{return build<u64,Box<u64>>(x.v);}}fn read<T:A>(x:T)->T::Item{return T::get(x);}fn main()->u64{let x=Counter{v:42};let y=read<Counter>(x);return y.v;}'

    unit="trait A{type Item;fn consume(x:Self)->Self::Item;}#[copy]struct C{v:u64}impl A for C{type Item=();fn consume(x:Self){return;}}fn use_it<T:A>(x:T)->T::Item{return T::consume(x);}fn main()->u64{let x=C{v:0};use_it<C>(x);return 42;}"
    self_rhs="trait A{type Item;fn copy_it(x:Self)->Self::Item;}#[copy]struct C{v:u64}impl A for C{type Item=Self;fn copy_it(x:Self)->C{return x;}}fn use_it<T:A>(x:T)->T::Item{return T::copy_it(x);}fn main()->u64{let x=C{v:42};let y=use_it<C>(x);return y.v;}"
    distinct_instances="trait A{type Item;fn get(x:Self)->Self::Item;}#[copy]struct X{v:u64}#[copy]struct Y{v:u64}impl A for X{type Item=u64;fn get(x:Self)->u64{return x.v;}}impl A for Y{type Item=bool;fn get(x:Self)->bool{return x.v==42;}}fn read<T:A>(x:T)->(T::Item,u64){return(T::get(x),0);}fn main()->u64{let x=X{v:42};let y=Y{v:42};let(a,b)=read<X>(x);let(c,d)=read<Y>(y);let(e,f)=read<X>(x);if c&&e==a{return a+b+d+f;}return 0;}"
    good=[("scalar",base,()),("nominal-caller-shadow",shadow,()),("tuple",tuple_case,()),("same-owner-two-bounds",multi,()),("noncopy-nested-alias",alias,modules),("where",base.replace("read<T: Select>(x: T) -> T::Item","read<T>(x: T) -> T::Item where T: Select"),()),("unit",unit,()),("self-rhs",self_rhs,()),("same-function-distinct-envs",distinct_instances,())]
    bad=[("unknown-member",base.replace("T::Item","T::Missing"),()),("unbounded",base.replace("read<T: Select>","read<T>"),()),("nominal-projection",base.replace("T::Item","Counter::Item"),()),("wrong-proof",alias.replace("fn read<T:A>","fn read<T:B>"),modules),("unused-unknown","trait A{type Item;}fn unused<T:A>(x:T)->T::Missing{return x;}fn main()->u64{return 42;}",()),("unused-unbounded","fn unused<T>(x:T)->T::Item{return x;}fn main()->u64{return 42;}",()),
         ("local-projection",base.replace("return T::select(x);","let y:T::Item=T::select(x);return y;"),()),("wrong-body",base.replace("return T::select(x);","return false;"),()),
         ("missing-impl",base.replace("impl Select for Counter","impl Counter").replace("type Item = u64;",""),()),
         ("owner-reuse",alias.replace("let p=relay<Owner>(x);","let p=relay<Owner>(x);let z=relay<Owner>(x);"),modules),
         ("unknown-required-trait",base.replace("read<T: Select>","read<T: Missing>"),()),
         ("wrong-other-bound","trait A{type Item;}trait B{type Other;}fn unused<T:A>(x:T)->T::Other{return x;}fn main()->u64{return 42;}",()),
         ("struct-projection","struct A<T>{field:T::Item}fn main()->u64{return 42;}",()),
         ("applied-rhs-deferred",applied,()),
         ("nested-applied-parameter",base.replace("x: T) -> T::Item","x: T) -> Box<T::Item>"),()),
         ("region-param",base.replace("x: T) -> T::Item","x: T @ id) -> T::Item"),()),
         ("region-result",base.replace("x: T) -> T::Item","x: T) -> T::Item @ id"),()),
         ("async",base.replace("fn read","async fn read"),()),
         ("duplicate-bound",base.replace("read<T: Select>(x: T) -> T::Item","read<T: Select>(x: T) -> T::Item where T: Select"),()),
         ("wrong-env-result",distinct_instances.replace("return a+b+d+f;","return c;"),()),
         ("reference-projection",base.replace(")-> T::Item",")-> &T::Item").replace(") -> T::Item",") -> &T::Item"),()),
         ("frozen-projection",base.replace(") -> T::Item",") -> frozen T::Item"),())]
    with tempfile.TemporaryDirectory(prefix="natk-native-projected-") as temp:
        path=Path(temp)/"case.wasm"
        for profile in ("@core-release","@core-debug"):
            for name,source,mods in good:
                r=invoke(args.command,profile,source,mods)
                assert r.returncode==0 and r.stdout and not r.stderr,(profile,name,r.returncode,r.stderr)
                path.write_bytes(r.stdout)
                subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(path)],check=True)
                wat=subprocess.check_output(["wasm-tools","print",str(path)],text=True)
                assert all(t not in wat for t in ("(import ","(memory ","(table ","(global ","call_indirect")),(profile,name,wat)
                value=subprocess.run(["wasmtime","run","--invoke","_start",str(path)],capture_output=True,text=True,check=True)
                assert value.stdout.strip()=="42",(profile,name,value.stdout)
                if name=="scalar":
                    concrete=base.replace("T::Item","u64")
                    prior=invoke(args.command,profile,concrete)
                    assert prior.returncode==0 and prior.stdout==r.stdout and not prior.stderr,(profile,name,"explicit concrete mismatch")
                print("PASS",profile,name,"42",flush=True)
            for name,source,mods in bad:
                r=invoke(args.command,profile,source,mods)
                assert r.returncode!=0 and not r.stdout and r.stderr,(profile,name,r.returncode,len(r.stdout),r.stderr)
                code=int(r.stderr.strip())&1023
                syntax={"local-projection","struct-projection","nested-applied-parameter","region-param","region-result","async"}
                body={"wrong-proof","wrong-body","owner-reuse","wrong-env-result"}
                expected=112 if name in syntax else 301 if name in body else 117 if name=="applied-rhs-deferred" else 152
                assert code==expected,(profile,name,code,expected)
                print("PASS",profile,name,"rejected",code,"published=0",flush=True)
if __name__=="__main__":main()

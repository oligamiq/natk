#!/usr/bin/env python3
"""Native concrete associated types: real execution and checked refusal."""
import argparse
from pathlib import Path
import subprocess
import tempfile
from test_native_trait_foundation import FIXTURES, invoke

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command",type=Path)
    args=parser.parse_args()
    sample=(FIXTURES/"associated-item.nk").read_text()
    tuple_case="trait Select{type Item;fn pair(x:Self,y:Self::Item)->(Self::Item,u64);}#[copy]struct Counter{count:u64}impl Select for Counter{type Item=u64;fn pair(x:Self,y:u64)->(u64,u64){return(x.count,y);}}fn main()->u64{let x=Counter{count:40};let(a,b)=Counter::pair(x,2);return a+b;}"
    modules=(("api","pub trait Select{fn select(x:Self)->Self::Item;type Item;}"),("model","#[noncopy]pub enum Payload{Value(u64)}#[noncopy]pub enum Other{Value(u64)}"))
    owner="use api::Select as Contract;use model::Payload as Exact;use model::Payload as Alias;use model::Other;#[noncopy]enum Owner{Value(Exact)}impl Contract for Owner{fn select(x:Self)->Alias{match x{Owner::Value(v)=>{return v;},}}type Item=Exact;}fn main()->u64{let x=Owner::Value(Exact::Value(42));let y=Owner::select(x);match y{Exact::Value(v)=>{return v;},}}"
    marker="trait Marker{type Item;}#[copy]struct Counter{count:u64}impl Marker for Counter{type Item=Self;}fn main()->u64{return 42;}"
    multi="trait A{type Item;type Second;fn first(x:Self)->Self::Item;fn second(x:Self)->Self::Second;}#[copy]struct C{v:u64}impl A for C{type Second=bool;fn first(x:Self)->u64{return x.v;}type Item=u64;fn second(x:Self)->bool{return true;}}fn read<T:A>(x:T)->u64{return T::first(x);}fn main()->u64{let x=C{v:42};if C::second(x){return read<C>(x);}return 0;}"
    distinct="trait A{type Item;fn get(x:Self)->Self::Item;}trait B{type Item;fn get(x:Self)->Self::Item;}#[copy]struct C{v:u64}impl A for C{type Item=u64;fn get(x:Self)->u64{return x.v;}}impl B for C{type Item=bool;fn get(x:Self)->bool{return true;}}fn a<T:A>(x:T)->u64{return T::get(x);}fn b<T:B>(x:T)->bool{return T::get(x);}fn main()->u64{let x=C{v:42};if b<C>(x){return a<C>(x);}return 0;}"
    unit="trait A{type Item;fn nothing(x:Self)->Self::Item;}#[copy]struct C{v:u64}impl A for C{type Item=();fn nothing(x:Self){return;}}fn main()->u64{let x=C{v:0};C::nothing(x);return 42;}"
    good=[("associated-item",sample,()),("nested-tuple",tuple_case,()),("noncopy-imported-alias",owner,modules),("marker-self",marker,()),
        ("multiple-members",multi,()),("same-owner-distinct-traits",distinct,()),("unit-projection",unit,()),
        ("contextual-type", "fn type(x:u64)->u64{return x;}fn main()->u64{return type(42);}",()),
        ("marker-reference-rhs",marker.replace("type Item=Self;", "type Item=&u64;"),()),
        ("marker-frozen-rhs",marker.replace("type Item=Self;", "type Item=frozen u64;"),()),
        ("unused-valid-bounded-projection","trait A{type Item;}fn f<T:A>(x:T)->T::Item{return x;}fn main()->u64{return 42;}",())]
    bad=[(name,sample.replace(a,b),()) for name,a,b in [
        ("missing","type Item = u64;",""),("extra","type Item = u64;","type Item=u64;type Extra=bool;"),
        ("duplicate-definition","type Item = u64;","type Item=u64;type Item=u64;"),
        ("duplicate-declaration","type Item;","type Item;type Item;"),
        ("missing-rhs","type Item = u64;","type Item=Missing;"),
        ("unknown-projection","Self::Item","Self::Missing"),("nonself-projection","Self::Item","Counter::Item"),
        ("wrong-shape","type Item = u64;","type Item=bool;"),
        ("recursive-rhs","type Item = u64;","type Item=Self::Item;"),
        ("inherent-type","impl Select for Counter","impl Counter"),
        ("ordinary-projection","fn main() -> u64","fn main() -> Counter::Item"),
        ("impl-signature-projection","fn select(x: Self) -> u64","fn select(x: Self) -> Self::Item"),
    ]]
    bad += [("wrong-nominal",owner.replace("type Item=Exact;","type Item=Other;"),modules),
        ("marker-missing",marker.replace("type Item=Self;",""),()),("marker-unresolved",marker.replace("type Item=Self;","type Item=Missing;"),()),
        ("default","trait A{type Item=u64;}fn main()->u64{return 42;}",()),
        ("gat","trait A{type Item<T>;}fn main()->u64{return 42;}",()),
        ("reserved-member","trait A{type u64;}fn main()->u64{return 42;}",()),
        ("unused-unknown-bounded-projection","trait A{type Item;}fn f<T:A>(x:T)->T::Missing{return x;}fn main()->u64{return 42;}",()),
        ("mismatched-member-order",multi.replace("type Second=bool;","type Second=u64;"),()),
        ("duplicate-type-with-same-count",multi.replace("type Second=bool;","type Item=bool;"),()),
        ("missing-method-with-same-count",multi.replace("fn second(x:Self)->bool{return true;}","type Extra=bool;"),()),
        ("other-trait-member",distinct.replace("type Item=u64;fn get","type Item=bool;fn get"),()),
        ("applied-rhs-deferred","trait A{type Item;}#[copy]struct Box<T>{v:T}#[copy]struct C{v:u64}impl A for C{type Item=Box<u64>;}fn main()->u64{return 42;}",()),
        ("nested-applied-projection-deferred","trait A{type Item;fn get(x:Self)->Box<Self::Item>;}#[copy]struct Box<T>{v:T}fn main()->u64{return 42;}",()),
        ("generic-owner","trait A{type Item;}#[copy]struct Box<T>{v:T}impl A for Box<u64>{type Item=u64;}fn main()->u64{return 42;}",())]
    with tempfile.TemporaryDirectory(prefix="natk-native-associated-") as tmp:
        path=Path(tmp)/"case.wasm"
        for profile in ("@core-release","@core-debug"):
            for name,source,mods in good:
                r=invoke(args.command,profile,source,mods)
                assert r.returncode==0 and r.stdout and not r.stderr,(profile,name,r.returncode,r.stderr)
                path.write_bytes(r.stdout)
                subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(path)],check=True)
                wat=subprocess.check_output(["wasm-tools","print",str(path)],text=True)
                assert all(t not in wat for t in ("(import ","(table ","(memory ","(global ","call_indirect")),(name,wat)
                value=subprocess.run(["wasmtime","run","--invoke","_start",str(path)],capture_output=True,text=True,check=True)
                assert value.stdout.strip()=="42",(name,value.stdout,value.stderr)
                if name=="associated-item":
                    concrete=sample.replace("type Item;","").replace("type Item = u64;","").replace("Self::Item","u64")
                    original=invoke(args.command,profile,concrete)
                    assert original.returncode==0 and not original.stderr and original.stdout==r.stdout,(profile,name,"concrete artifact mismatch")
                print("PASS",profile,name,"42",flush=True)
            for name,source,mods in bad:
                r=invoke(args.command,profile,source,mods)
                assert r.returncode and not r.stdout and r.stderr,(profile,name,r.returncode,len(r.stdout),r.stderr)
                code=int(r.stderr.strip())&1023
                syntax={"nonself-projection","recursive-rhs","inherent-type","ordinary-projection","impl-signature-projection","default","gat","nested-applied-projection-deferred","generic-owner"}
                assert code==(152 if name=="unused-unknown-bounded-projection" else 112 if name in syntax else 117),(profile,name,code)
                print("PASS",profile,name,"rejected",code,"published=0",flush=True)
if __name__=="__main__":main()

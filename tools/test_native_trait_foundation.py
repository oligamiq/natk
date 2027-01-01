#!/usr/bin/env python3
"""Actual Native T1 static trait fixtures; no Rust fallback or fake success."""
from __future__ import annotations
import argparse
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
FIXTURES = ROOT / "natk-core/tests/fixtures/trait-foundation"

def frame(name: str, source: str) -> bytes:
    data = source.encode()
    return name.encode() + b"\n" + str(len(data)).encode() + b"\n" + data + b"\n@\n"

def invoke(command: Path, marker: str, source: str, modules=()):
    bundle = frame(marker, source) + b"".join(frame(n,s) for n,s in modules)
    return subprocess.run(["wasmtime","run",str(command)],input=bundle,capture_output=True,timeout=60)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command",type=Path)
    args=parser.parse_args()
    model="pub trait Value{fn value(x:Self)->u64;}#[copy]pub struct Counter{pub count:u64}impl Value for Counter{fn value(x:Self)->u64{return x.count;}}"
    alias="use model::Value as Contract;use model::Counter;fn main()->u64{let c=Counter{count:42};return Counter::value(c);}"
    local_bound=FIXTURES/"bounded.nk"
    owner="trait Relay{fn relay(x:Self)->Self;}#[noncopy]enum Owner{Value(u64)}impl Relay for Owner{fn relay(x:Self)->Self{return x;}}fn main()->u64{let x=Owner::Value(42);let y=Owner::relay(x);match y{Owner::Value(v)=>{return v;},}}"
    marker="trait Error{}#[copy]struct Err{code:u64}impl Error for Err{}fn main()->u64{return 42;}"
    same_name="use one::Value as A;use two::Value as B;use one::Counter as C;use two::Counter as D;fn main()->u64{let x=C{count:40};let y=D{count:2};return C::value(x)+D::value(y);}"
    visible="use model::Value;use model::Counter;fn main()->u64{let c=Counter{count:42};return Counter::value(c);}"
    hidden=model+"impl Counter{fn value(x:Self)->u64{return x.count+9;}}"
    positives=[
        ("concrete",(FIXTURES/"concrete.nk").read_text(),(),42),
        ("concrete-other",(FIXTURES/"concrete-other.nk").read_text(),(),13),
        ("owner-roundtrip",owner,(),42),
        ("marker",marker,(),42),
        ("import-alias",alias,(("model",model),),42),
        ("same-named-modules",same_name,(("one",model),("two",model)),42),
        ("visible-trait-private-inherent",visible,(("model",hidden),),42),
    ]
    negative_names=["missing","extra","signature-mismatch","duplicate-impl","ambiguous-direct","no-impl"]
    negatives=[(name,(FIXTURES/(name+".nk")).read_text(),()) for name in negative_names]
    negatives += [
        ("private-trait",visible,(("model",model.replace("pub trait","trait")),)),
        ("private-inherent-no-trait","use model::Counter;fn main()->u64{let c=Counter{count:42};return Counter::value(c);}",(("model",hidden),)),
        ("foreign-owner", "use model::Value;use model::Counter;impl Value for Counter{fn value(x:Self)->u64{return x.count;}}fn main()->u64{return 42;}",(("model",model),)),
        ("unbounded-structural",local_bound.read_text().replace("T: Value","T"),()),
        ("native-inline-bound-deferred",local_bound.read_text(),()),
        ("unknown-unused-trait-signature","trait Value{fn value(x:Missing)->u64;}fn main()->u64{return 42;}",()),
        ("duplicate-unused-trait-method","trait Value{fn value(x:Self)->u64;fn value(x:Self)->u64;}fn main()->u64{return 42;}",()),
        ("same-layout-different-nominal","trait Relay{fn relay(x:Self)->Self;}#[copy]struct A{v:u64}#[copy]struct B{v:u64}impl Relay for A{fn relay(x:Self)->B{return B{v:x.v};}}fn main()->u64{return 42;}",()),
        ("reference-mode-mismatch","trait Update{fn inc(x:&mut Self);}#[copy]struct Count{v:u64}impl Update for Count{fn inc(x:&Self){return;}}fn main()->u64{return 42;}",()),
        ("unused-wrong-body","trait Value{fn value(x:Self)->u64;}#[copy]struct Counter{count:u64}impl Value for Counter{fn value(x:Self)->u64{return false;}}fn main()->u64{return 42;}",()),
        ("duplicate-marker-impl","trait Error{}#[copy]struct Problem{code:u64}impl Error for Problem{}impl Error for Problem{}fn main()->u64{return 42;}",()),
    ]
    with tempfile.TemporaryDirectory(prefix="natk-native-trait-") as t:
        path=Path(t)/"case.wasm"
        for profile in ["@core-release","@core-debug"]:
            for name,source,modules,expected in positives:
                result=invoke(args.command,profile,source,modules)
                assert result.returncode==0 and result.stdout and not result.stderr,(profile,name,result.returncode,result.stderr)
                path.write_bytes(result.stdout)
                subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(path)],check=True)
                wat=subprocess.check_output(["wasm-tools","print",str(path)],text=True)
                assert all(x not in wat for x in ["(import ","(table ","(memory ","(global ","call_indirect"]),(profile,name,wat)
                value=subprocess.run(["wasmtime","run","--invoke","_start",str(path)],capture_output=True,text=True,check=True)
                assert value.stdout.strip()==str(expected),(profile,name,value.stdout,value.stderr)
                print("PASS",profile,name,"value",expected,flush=True)
            for name,source,modules in negatives:
                result=invoke(args.command,profile,source,modules)
                assert result.returncode!=0 and not result.stdout,(profile,name,result.returncode,len(result.stdout))
                print("PASS",profile,name,"rejected",int(result.stderr.strip())&1023,"published=0",flush=True)
    print("Native T1 concrete static trait execution and coherence passed")

if __name__=="__main__":
    main()

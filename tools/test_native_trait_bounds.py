#!/usr/bin/env python3
"""Native T2 RED/GREEN test against the supplied actual self-host command."""
from pathlib import Path
import argparse, subprocess, tempfile
from test_native_trait_foundation import FIXTURES, invoke

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("command", type=Path)
    args = p.parse_args()
    imported = "pub trait Value{fn value(x:Self)->u64;}"
    modules = (("one", imported), ("two", imported))
    alias = "use one::Value as A;use two::Value as B;#[copy]struct Counter{count:u64}impl A for Counter{fn value(x:Self)->u64{return x.count;}}fn read<T:A>(x:T)->u64{return T::value(x);}fn main()->u64{let c=Counter{count:42};return read<Counter>(c);}"
    multi = "trait First{fn value(x:Self)->u64;}trait Second{fn value(x:Self)->u64;}#[copy]struct Number{v:u64}impl First for Number{fn value(x:Self)->u64{return x.v;}}impl Second for Number{fn value(x:Self)->u64{return x.v+2;}}fn first<T:First>(x:T)->u64{return T::value(x);}fn both<A:First,B:Second>(x:A,y:B)->u64{return first<A>(x)+B::value(y);}fn main()->u64{let x=Number{v:20};return both<Number,Number>(x,x);}"
    def fixture(name): return (FIXTURES / (name+".nk")).read_text()
    positives = [(n, fixture(n), ()) for n in ("bounded","bound-directed","bound-marker","bound-nested","bound-owner")]
    positives += [("imported-alias",alias,modules),("multiple-distinct-parameters",multi,()),
        ("mixed-bound-unbound",multi.replace("both<A:First,B:Second>","both<U,A:First,B:Second,>").replace("both<Number,Number>","both<u64,Number,Number>"),())]
    generic_origin="trait A{} #[copy]struct Box<T>{value:T}impl<U> Box<U>{fn make(v:U)->Self{return Self{value:v};}}fn build<V,P>(v:V)->P{return P::make(v);}fn f<T:A>(x:T)->u64{return 42;}fn main()->u64{let b=build<u64,Box<u64>>(1);return f<Box<u64>>(b);}"
    positives.append(("generic-origin-unbounded-control",generic_origin.replace("f<T:A>","f<T>"),()))
    negatives = [(n, fixture(n), ()) for n in ("bound-not-structural","bound-missing-member","bound-marker-missing","bound-unknown-unused")]
    negatives += [
        ("wrong-same-spelling-trait",alias.replace("read<T:A>","read<T:B>"),modules),
        ("duplicate-param","trait A{} fn f<T:A,T:A>(x:T)->u64{return 42;}fn main()->u64{return 42;}",()),
        ("primitive-bound","trait A{} fn f<T:u64>(x:T)->u64{return 42;}fn main()->u64{return 42;}",()),
        ("multi-bound-deferred","trait A{} fn f<T:A+A>(x:T)->u64{return 42;}fn main()->u64{return 42;}",()),
        ("struct-bound-deferred","trait A{} struct Box<T:A>{value:T}fn main()->u64{return 42;}",()),
        ("method-bound-deferred","trait A{} #[copy]struct X{v:u64}impl X{fn f<T:A>(x:T)->u64{return 42;}}fn main()->u64{return 42;}",()),
        ("region-bound-deferred","trait A{} fn f<'a,T:A>(x:T)->u64{return 42;}fn main()->u64{return 42;}",()),
        ("where-deferred","trait A{} fn f<T:A>(x:T)->u64 where T:A{return 42;}fn main()->u64{return 42;}",()),
        ("private-bound","use one::Value as A;#[copy]struct X{v:u64}fn f<T:A>(x:T)->u64{return 42;}fn main()->u64{return 42;}",(("one",imported.replace("pub trait","trait")),)),
        ("unbounded-does-not-gain-trait",fixture("bounded").replace("T: Value","T"),()),
        ("generic-bound-member-deferred",fixture("bounded").replace("T::value(x)","T::value<u64>(x)"),()),
        ("nominal-not-trait",fixture("bounded").replace("T: Value","T: Counter"),()),
        ("bounded-nominal-generic-origin", generic_origin,()),
    ]
    with tempfile.TemporaryDirectory(prefix="natk-native-trait-t2-") as tmp:
        path=Path(tmp)/"case.wasm"
        for profile in ("@core-release","@core-debug"):
            for name, source, mods in positives:
                r=invoke(args.command,profile,source,mods)
                assert r.returncode==0 and r.stdout and not r.stderr,(profile,name,r.returncode,r.stderr)
                path.write_bytes(r.stdout)
                subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(path)],check=True)
                wat=subprocess.check_output(["wasm-tools","print",str(path)],text=True)
                assert all(tok not in wat for tok in ("(import ","(table ","(memory ","(global ","call_indirect")),(profile,name,wat)
                value=subprocess.run(["wasmtime","run","--invoke","_start",str(path)],capture_output=True,text=True,check=True)
                assert value.stdout.strip()=="42",(profile,name,value.stdout,value.stderr)
                print("PASS",profile,name,"value 42",flush=True)
            for name,source,mods in negatives:
                r=invoke(args.command,profile,source,mods)
                assert r.returncode!=0 and not r.stdout,(profile,name,r.returncode,len(r.stdout))
                if name=="bounded-nominal-generic-origin": assert int(r.stderr.strip())&1023==152,(profile,name,r.stderr)
                print("PASS",profile,name,"rejected",int(r.stderr.strip())&1023,"published=0",flush=True)

if __name__=="__main__": main()

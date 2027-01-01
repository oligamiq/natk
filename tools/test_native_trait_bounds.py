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
    # Exact Rust T3a where spelling normalizes to the same static proof.
    pairs = [
        ("where-bounded", fixture("where-bounded"), fixture("bounded"), ()),
        ("where-directed", fixture("bound-directed").replace("read<T: Value>(x:T)->u64", "read<T>(x:T)->u64 where T:Value"), fixture("bound-directed"), ()),
        ("where-marker", fixture("bound-marker").replace("consume<E:Error>(e:E)->u64", "consume<E>(e:E)->u64 where E:Error"), fixture("bound-marker"), ()),
        ("where-nested", fixture("bound-nested").replace("read<T:Value>(x:T)->u64", "read<T>(x:T)->u64 where T:Value").replace("relay<U:Value>(x:U)->u64", "relay<U>(x:U)->u64 where U:Value"), fixture("bound-nested"), ()),
        ("where-owner", fixture("bound-owner").replace("forward<T:Relay>(x:T)->T", "forward<T>(x:T)->T where T:Relay"), fixture("bound-owner"), ()),
        ("where-alias", alias.replace("read<T:A>(x:T)->u64", "read<T>(x:T)->u64 where T:A"), alias, modules),
        ("where-multiple", multi.replace("both<A:First,B:Second>(x:A,y:B)->u64", "both<A,B>(x:A,y:B)->u64 where A:First,B:Second"), multi, ()),
        ("where-mixed", multi.replace("both<A:First,B:Second>(x:A,y:B)->u64", "both<A:First,B>(x:A,y:B)->u64 where B:Second"), multi, ()),
        ("where-reordered", multi.replace("both<A:First,B:Second>(x:A,y:B)->u64", "both<A,B>(x:A,y:B)->u64 where B:Second,A:First"), multi, ()),
    ]
    no_result="trait Marker{}#[copy]struct Counter{count:u64}impl Marker for Counter{}fn consume<T>(x:T) where T:Marker{return;}fn main()->u64{let c=Counter{count:42};consume<Counter>(c);return c.count;}"
    pairs.append(("where-no-result", no_result, no_result.replace("consume<T>(x:T) where T:Marker", "consume<T:Marker>(x:T)"), ()))
    assert all(src!=inline and " where " in src and " where " not in inline for _,src,inline,_ in pairs)
    positives += [(name,src,mods) for name,src,inline,mods in pairs]
    positives.append(("where-contextual-identifier", "fn where(x:u64)->u64{return x;}fn main()->u64{return where(42);}", ()))
    negatives = [(n, fixture(n), ()) for n in ("bound-not-structural","bound-missing-member","bound-marker-missing","bound-unknown-unused")]
    negatives += [
        ("wrong-same-spelling-trait",alias.replace("read<T:A>","read<T:B>"),modules),
        ("duplicate-param","trait A{} fn f<T:A,T:A>(x:T)->u64{return 42;}fn main()->u64{return 42;}",()),
        ("primitive-bound","trait A{} fn f<T:u64>(x:T)->u64{return 42;}fn main()->u64{return 42;}",()),
        ("multi-bound-deferred","trait A{} fn f<T:A+A>(x:T)->u64{return 42;}fn main()->u64{return 42;}",()),
        ("struct-bound-deferred","trait A{} struct Box<T:A>{value:T}fn main()->u64{return 42;}",()),
        ("method-bound-deferred","trait A{} #[copy]struct X{v:u64}impl X{fn f<T:A>(x:T)->u64{return 42;}}fn main()->u64{return 42;}",()),
        ("region-bound-deferred","trait A{} fn f<'a,T:A>(x:T)->u64{return 42;}fn main()->u64{return 42;}",()),
        ("where-duplicate-inline","trait A{} fn f<T:A>(x:T)->u64 where T:A{return 42;}fn main()->u64{return 42;}",()),
        ("where-unknown-binder", "trait A{}fn f<T>(x:T)->u64 where Missing:A{return 42;}fn main()->u64{return 42;}", ()),
        ("where-duplicate", "trait A{}fn f<T>(x:T)->u64 where T:A,T:A{return 42;}fn main()->u64{return 42;}", ()),
        ("where-unknown-trait", "fn f<T>(x:T)->u64 where T:Missing{return 42;}fn main()->u64{return 42;}", ()),
        ("where-no-template", "trait A{}fn f(x:u64)->u64 where T:A{return 42;}fn main()->u64{return 42;}", ()),
        ("where-associated", "trait A{}#[copy]struct X{v:u64}impl X{fn f<T>(x:T)->u64 where T:A{return 42;}}fn main()->u64{return 42;}", ()),
        ("where-region", "trait A{}fn f<'a,T>(x:T)->u64 where T:A{return 42;}fn main()->u64{return 42;}", ()),
        ("where-async", "trait A{}async fn f<T>(x:T)->u64 where T:A{return 42;}fn main()->u64{return 42;}", ()),
        ("where-multiple-bound", "trait A{}trait B{}fn f<T>(x:T)->u64 where T:A+B{return 42;}fn main()->u64{return 42;}", ()),
        ("where-trailing-comma", "trait A{}fn f<T>(x:T)->u64 where T:A,{return 42;}fn main()->u64{return 42;}", ()),
        ("where-aggregate", "trait A{}struct Box<T> where T:A{value:T}fn main()->u64{return 42;}", ()),
        ("where-host", "trait A{}extern fn f<T>(x:T)->u64 where T:A;fn main()->u64{return 42;}", ()),
        ("where-marker-missing", fixture("bound-marker-missing").replace("consume<E:Error>(e:E)->u64", "consume<E>(e:E)->u64 where E:Error"), ()),
        ("where-wrong-alias", alias.replace("read<T:A>(x:T)->u64", "read<T>(x:T)->u64 where T:B"), modules),
        ("where-private", "use one::Value as A;fn f<T>(x:T)->u64 where T:A{return 42;}fn main()->u64{return 42;}", (("one",imported.replace("pub trait","trait")),)),
        ("where-primitive", "trait A{}fn f<T>(x:T)->u64 where T:u64{return 42;}fn main()->u64{return 42;}", ()),
        ("where-generic-owner-deferred", generic_origin.replace("f<T:A>(x:T)->u64", "f<T>(x:T)->u64 where T:A"), ()),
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
                if any(name==pair[0] for pair in pairs):
                    inline=next(pair[2] for pair in pairs if pair[0]==name)
                    prior=invoke(args.command,profile,inline,mods)
                    assert prior.returncode==0 and not prior.stderr and prior.stdout==r.stdout,(profile,name,"inline/where artifact mismatch")
            for name,source,mods in negatives:
                r=invoke(args.command,profile,source,mods)
                assert r.returncode!=0 and not r.stdout,(profile,name,r.returncode,len(r.stdout))
                if name in ("bounded-nominal-generic-origin","where-generic-owner-deferred","where-duplicate-inline","where-unknown-binder","where-duplicate","where-unknown-trait","where-marker-missing","where-wrong-alias","where-primitive"):
                    assert int(r.stderr.strip())&1023==152,(profile,name,r.stderr)
                if name in ("where-no-template","where-associated","where-region","where-async","where-multiple-bound","where-trailing-comma","where-aggregate","where-host"):
                    assert int(r.stderr.strip())&1023==112,(profile,name,r.stderr)
                if name=="where-private": assert int(r.stderr.strip())&1023==116,(profile,name,r.stderr)
                print("PASS",profile,name,"rejected",int(r.stderr.strip())&1023,"published=0",flush=True)

if __name__=="__main__": main()

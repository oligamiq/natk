#!/usr/bin/env python3
"""Internal concrete WordSlab: real Rust/Native Wasm + existing production backings.

Not Stage6A, a public key API, or proof of branch elimination. Fault-injection
cases deliberately refuse selected writes while all other calls delegate to the
production browser backing; they exercise rollback, not a fake storage engine.
"""
from __future__ import annotations
import argparse, json, re, subprocess, tempfile
from pathlib import Path
from test_native_trait_foundation import invoke

ROOT = Path(__file__).resolve().parents[1]
EXAMPLE = ROOT / "examples/codes/word-slab.nk"
WORDS = (ROOT / "library/alloc/words.nk").read_text()
ENTRY = "// WORD_SLAB_EXAMPLE_ENTRY"
# RED source retains real imports and the promised entry contract even when
# the implementation does not yet exist.
IMPORTS = "use alloc::words::Provider;use alloc::words::Block;use alloc::words::ProviderResult;use alloc::words::BlockResult;use alloc::words::Closing;use alloc::words::open;use alloc::words::finish;use alloc::words::close;use alloc::words::set;use alloc::words::Status;"
MAIN = """
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn main()->u64{match open(){ProviderResult::Ok(p)=>{let n=case(&p);return n+settle(p);},ProviderResult::Err(e)=>{return 2000+e;},}}
"""
TESTS = r"""
fn is_live(b:&Block,k:WordKey,v:u64)->bool{match slab_lookup(&b,k){SlabRead::Found(x)=>{return x==v;},SlabRead::Missing=>{return false;},SlabRead::Fault=>{return false;},}}
fn is_missing(b:&Block,k:WordKey)->bool{match slab_lookup(&b,k){SlabRead::Missing=>{return true;},SlabRead::Found(v)=>{return false;},SlabRead::Fault=>{return false;},}}
fn audit_is(b:&Block,slots:u64,live:u64,free:u64)->bool{match slab_audit(&b){SlabAudit::Valid(i)=>{return i.slots==slots&&i.live==live&&i.free==free;},SlabAudit::Fault=>{return false;},}}
fn drain_is(b:Block,n:u64)->u64{match slab_drain(b){SlabDrain::Done(v)=>{if v==n{return 42;}return 801;},SlabDrain::Fault=>{return 802;},}}
fn remove_is(b:&mut Block,k:WordKey,n:u64)->bool{match slab_remove(&mut b,k){SlabRemoval::Removed(v)=>{return v==n;},SlabRemoval::Missing=>{return false;},SlabRemoval::Fault=>{return false;},SlabRemoval::Poisoned=>{return false;},}}
fn full_is(b:&mut Block,n:u64)->bool{match slab_insert(&mut b,n){SlabInsertion::Full(v)=>{return v==n;},SlabInsertion::Stored(k)=>{return false;},SlabInsertion::Exhausted(v)=>{return false;},SlabInsertion::Fault(v)=>{return false;},SlabInsertion::Poisoned(v)=>{return false;},}}
fn insertion_fault_is(b:&mut Block,n:u64)->bool{match slab_insert(&mut b,n){SlabInsertion::Fault(v)=>{return v==n;},SlabInsertion::Full(v)=>{return false;},SlabInsertion::Stored(k)=>{return false;},SlabInsertion::Exhausted(v)=>{return false;},SlabInsertion::Poisoned(v)=>{return false;},}}
fn insertion_poison_is(b:&mut Block,n:u64)->bool{match slab_insert(&mut b,n){SlabInsertion::Poisoned(v)=>{return v==n;},SlabInsertion::Full(v)=>{return false;},SlabInsertion::Stored(k)=>{return false;},SlabInsertion::Exhausted(v)=>{return false;},SlabInsertion::Fault(v)=>{return false;},}}
fn removal_fault_is(b:&mut Block,k:WordKey)->bool{match slab_remove(&mut b,k){SlabRemoval::Fault=>{return true;},SlabRemoval::Removed(v)=>{return false;},SlabRemoval::Missing=>{return false;},SlabRemoval::Poisoned=>{return false;},}}
fn removal_missing_is(b:&mut Block,k:WordKey)->bool{match slab_remove(&mut b,k){SlabRemoval::Missing=>{return true;},SlabRemoval::Removed(v)=>{return false;},SlabRemoval::Fault=>{return false;},SlabRemoval::Poisoned=>{return false;},}}
fn exhaustion_is(b:&mut Block,n:u64)->bool{match slab_insert(&mut b,n){SlabInsertion::Exhausted(v)=>{return v==n;},SlabInsertion::Full(v)=>{return false;},SlabInsertion::Stored(k)=>{return false;},SlabInsertion::Fault(v)=>{return false;},SlabInsertion::Poisoned(v)=>{return false;},}}
fn removal_poison_is(b:&mut Block,k:WordKey)->bool{match slab_remove(&mut b,k){SlabRemoval::Poisoned=>{return true;},SlabRemoval::Removed(v)=>{return false;},SlabRemoval::Missing=>{return false;},SlabRemoval::Fault=>{return false;},}}
fn audit_fault(b:&Block)->bool{match slab_audit(&b){SlabAudit::Fault=>{return true;},SlabAudit::Valid(i)=>{return false;},}}
"""
def case_body(capacity, statements):
    # Keep the sole owner in the caller, including failure paths. The borrowed
    # scenario can branch freely without requiring branch-sensitive ownership.
    count = re.search(r"return drain_is\(owner,(\d+)\);", statements)
    body = re.sub(r"return drain_is\(owner,\d+\);", "return 42;", statements)
    body = body.replace("close(owner);", "").replace("return fail_owner(owner,899)", "return 899")
    finish = ("let d=drain_is(owner," + count[1] + ");if n!=42{return n;}return d;"
              if count else "close(owner);return n;")
    return f"""
fn scenario(owner:&mut Block)->u64{{{body}}}
fn case(p:&Provider)->u64{{match slab_reserve(&p,{capacity}){{
    BlockResult::Ok(b)=>{{let mut owner=b;let n=scenario(&mut owner);{finish}}},
    BlockResult::Err(e)=>{{return 900+e;}},
}}}}
"""

def refusal(capacity):
    return f"""fn case(p:&Provider)->u64{{match slab_reserve(&p,{capacity}){{BlockResult::Ok(b)=>{{close(b);return 900;}},BlockResult::Err(e)=>{{return 42;}},}}}}"""

def key(name, value):
    return f"let {name}=match slab_insert(&mut owner,{value}){{SlabInsertion::Stored(k)=>k,SlabInsertion::Full(v)=>return fail_owner(owner,899),SlabInsertion::Exhausted(v)=>return fail_owner(owner,899),SlabInsertion::Fault(v)=>return fail_owner(owner,899),SlabInsertion::Poisoned(v)=>return fail_owner(owner,899),}};"

CASES = [
    # name, words budget, test source (None = actual example), injected fault
    # coordinates (operation, attempt), exact expected backing attempts.
    ("demo", 8, None, [], {"provider_open":1,"block_alloc":1,"block_push":8,"block_set":9,"block_truncate":0,"block_close":1,"provider_close":1}, [8]),
    ("zero", 2, case_body(0, """if !audit_is(&owner,0,0,0)||!full_is(&mut owner,18446744073709551615){close(owner);return 100;}return drain_is(owner,0);"""), [], {"block_alloc":1,"block_push":2,"block_set":0,"block_close":1,"provider_close":1}, [2]),
    ("budget",7,refusal(3),[],{"block_alloc":1,"block_push":0,"block_set":0,"block_close":0,"provider_close":1},[8]),
    ("overflow",8,refusal(9223372036854775807),[],{"block_alloc":0,"block_push":0,"block_set":0,"block_close":0,"provider_close":1},[]),
    ("stale",4,case_body(1, """let old=match slab_insert(&mut owner,11){SlabInsertion::Stored(k)=>k,SlabInsertion::Full(v)=>return fail_owner(owner,899),SlabInsertion::Exhausted(v)=>return fail_owner(owner,899),SlabInsertion::Fault(v)=>return fail_owner(owner,899),SlabInsertion::Poisoned(v)=>return fail_owner(owner,899),};if !remove_is(&mut owner,old,11)||!removal_missing_is(&mut owner,old){close(owner);return 101;}let fresh=match slab_insert(&mut owner,18446744073709551615){SlabInsertion::Stored(k)=>k,SlabInsertion::Full(v)=>return fail_owner(owner,899),SlabInsertion::Exhausted(v)=>return fail_owner(owner,899),SlabInsertion::Fault(v)=>return fail_owner(owner,899),SlabInsertion::Poisoned(v)=>return fail_owner(owner,899),};if fresh.index!=old.index||fresh.generation!=old.generation+1||!is_missing(&owner,old)||!removal_missing_is(&mut owner,old)||!is_live(&owner,fresh,18446744073709551615)||!is_missing(&owner,WordKey{index:99,generation:1})||!audit_is(&owner,1,1,0){close(owner);return 102;}return drain_is(owner,1);"""),[],{"block_push":4,"block_set":6,"block_close":1,"provider_close":1},[4]),
    ("cycle",4,case_body(1, """let key=match slab_insert(&mut owner,11){SlabInsertion::Stored(k)=>k,SlabInsertion::Full(v)=>return fail_owner(owner,899),SlabInsertion::Exhausted(v)=>return fail_owner(owner,899),SlabInsertion::Fault(v)=>return fail_owner(owner,899),SlabInsertion::Poisoned(v)=>return fail_owner(owner,899),};if !remove_is(&mut owner,key,11){close(owner);return 103;}match set(&mut owner,3,1){Status::Ok=>{},Status::Err(e)=>{close(owner);return 104;},}let bad=audit_fault(&owner);close(owner);if bad{return 42;}return 105;"""),[],{"block_push":4,"block_set":4,"block_close":1,"provider_close":1},[4]),
    ("exhausted",4,case_body(1, """let key=match slab_insert(&mut owner,11){SlabInsertion::Stored(k)=>k,SlabInsertion::Full(v)=>return fail_owner(owner,899),SlabInsertion::Exhausted(v)=>return fail_owner(owner,899),SlabInsertion::Fault(v)=>return fail_owner(owner,899),SlabInsertion::Poisoned(v)=>return fail_owner(owner,899),};if !remove_is(&mut owner,key,11){close(owner);return 106;}match set(&mut owner,2,18446744073709551614){Status::Ok=>{},Status::Err(e)=>{close(owner);return 107;},}if !exhaustion_is(&mut owner,77)||!audit_is(&owner,1,0,1){close(owner);return 108;}return drain_is(owner,0);"""),[],{"block_push":4,"block_set":4,"block_close":1,"provider_close":1},[4]),
    ("append-rollback",4,case_body(1, """if !insertion_fault_is(&mut owner,11)||!audit_is(&owner,0,0,0){close(owner);return 109;}let k=match slab_insert(&mut owner,22){SlabInsertion::Stored(k)=>k,SlabInsertion::Full(v)=>return fail_owner(owner,899),SlabInsertion::Exhausted(v)=>return fail_owner(owner,899),SlabInsertion::Fault(v)=>return fail_owner(owner,899),SlabInsertion::Poisoned(v)=>return fail_owner(owner,899),};if !is_live(&owner,k,22){close(owner);return 110;}return drain_is(owner,1);"""),[["block_push",4]],{"block_push":6,"block_set":0,"block_truncate":1,"block_close":1,"provider_close":1},[4]),
    ("reuse-rollback",4,case_body(1, """let k=match slab_insert(&mut owner,11){SlabInsertion::Stored(k)=>k,SlabInsertion::Full(v)=>return fail_owner(owner,899),SlabInsertion::Exhausted(v)=>return fail_owner(owner,899),SlabInsertion::Fault(v)=>return fail_owner(owner,899),SlabInsertion::Poisoned(v)=>return fail_owner(owner,899),};if !remove_is(&mut owner,k,11)||!insertion_fault_is(&mut owner,22)||!audit_is(&owner,1,0,1){close(owner);return 111;}let fresh=match slab_insert(&mut owner,22){SlabInsertion::Stored(k)=>k,SlabInsertion::Full(v)=>return fail_owner(owner,899),SlabInsertion::Exhausted(v)=>return fail_owner(owner,899),SlabInsertion::Fault(v)=>return fail_owner(owner,899),SlabInsertion::Poisoned(v)=>return fail_owner(owner,899),};if !is_missing(&owner,k)||!is_live(&owner,fresh,22)||fresh.generation!=k.generation+1{close(owner);return 112;}return drain_is(owner,1);"""),[["block_set",6]],{"block_push":4,"block_set":11,"block_close":1,"provider_close":1},[4]),
    ("remove-rollback",4,case_body(1, """let key=match slab_insert(&mut owner,11){SlabInsertion::Stored(k)=>k,SlabInsertion::Full(v)=>return fail_owner(owner,899),SlabInsertion::Exhausted(v)=>return fail_owner(owner,899),SlabInsertion::Fault(v)=>return fail_owner(owner,899),SlabInsertion::Poisoned(v)=>return fail_owner(owner,899),};if !removal_fault_is(&mut owner,key)||!is_live(&owner,key,11)||!audit_is(&owner,1,1,0){close(owner);return 113;}if !remove_is(&mut owner,key,11){close(owner);return 114;}return drain_is(owner,0);"""),[["block_set",2]],{"block_push":4,"block_set":6,"block_close":1,"provider_close":1},[4]),
    ("orphan-vacancy",6,case_body(2,key("a",11)+key("b",22)+"""if !remove_is(&mut owner,a,11)||!remove_is(&mut owner,b,22){close(owner);return 116;}match set(&mut owner,1,1){Status::Ok=>{},Status::Err(e)=>{close(owner);return 117;},}let bad=audit_fault(&owner);close(owner);if bad{return 42;}return 118;"""),[],{"block_push":6,"block_set":7,"block_close":1,"provider_close":1},[6]),
    ("long-cycle",6,case_body(2,key("a",11)+key("b",22)+"""if !remove_is(&mut owner,a,11)||!remove_is(&mut owner,b,22){close(owner);return 119;}match set(&mut owner,3,2){Status::Ok=>{},Status::Err(e)=>{close(owner);return 120;},}let bad=audit_fault(&owner);close(owner);if bad{return 42;}return 121;"""),[],{"block_push":6,"block_set":7,"block_close":1,"provider_close":1},[6]),
    ("reserve-rollback",4,refusal(1),[["block_push",2]],{"block_alloc":1,"block_push":2,"block_set":0,"block_close":1,"provider_close":1},[4]),
    ("remove-poison",4,case_body(1,key("k",11)+"""let failed=removal_poison_is(&mut owner,k);close(owner);if failed{return 42;}return 122;"""),[["block_set",2],["block_set",3]],{"block_push":4,"block_set":3,"block_close":1,"provider_close":1},[4]),
    ("append-poison",4,case_body(1, """let failed=insertion_poison_is(&mut owner,11);close(owner);if failed{return 42;}return 115;"""),[["block_push",4],["block_truncate",1]],{"block_push":4,"block_truncate":1,"block_close":1,"provider_close":1},[4]),
]
# Production host calls remain the actual host.mjs backing. The wrapper merely
# counts attempted operations and optionally refuses a specified mutation.
NODE = r"""
import fs from 'node:fs';import assert from 'node:assert/strict';
import {createBacking} from './playground/host.mjs';
const [path,words,faultText,expectText,allocText]=process.argv.slice(1);
const faults=JSON.parse(faultText),expected=JSON.parse(expectText),allocs=JSON.parse(allocText);
const host=createBacking(new Uint8Array(),{words:Number(words)}), calls={},requested=[],fired=[];
const storage=Object.fromEntries(Object.entries(host.imports['natk.storage.v1']).map(([name,fn])=>[name,(...args)=>{
  calls[name]=(calls[name]||0)+1;
  if(name==='block_alloc')requested.push(Number(args[1]));
  if(faults.some(([op,n])=>op===name&&n===calls[name])){
    assert(['block_push','block_set','block_truncate'].includes(name));fired.push([name,calls[name]]);
    return [1n,1n,args[0]];
  }
  return fn(...args);
}]));
const artifact=fs.readFileSync(path),mod=new WebAssembly.Module(artifact);
assert(WebAssembly.Module.imports(mod).every(i=>i.module==='natk.storage.v1'&&i.kind==='function'));
const value=new WebAssembly.Instance(mod,{'natk.storage.v1':storage}).exports._start();assert.equal(value,42n);host.finish();
assert.deepEqual(fired,faults);assert.deepEqual(requested,allocs);
for(const [k,n] of Object.entries(expected))assert.equal(calls[k]||0,n,k);
console.log(JSON.stringify({value:String(value),calls,requested,fired,settled:true}));
"""
def run(args, check=True, **kw):
    result=subprocess.run(args,capture_output=True,text=True,timeout=180,**kw)
    if check and result.returncode:
        raise AssertionError((args,result.returncode,result.stdout,result.stderr))
    return result

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cli",default="natk")
    p.add_argument("--native",type=Path)
    p.add_argument("--baseline",type=Path,help="optional previous verified Native command for exact Release bytes")
    p.add_argument("--runner",type=Path,help="optional strict Rust loader/runtime on no-fault Native artifacts")
    p.add_argument("--red",action="store_true")
    a=p.parse_args()
    with tempfile.TemporaryDirectory(prefix="natk-word-slab-") as t:
        out=Path(t)
        if a.red:
            source=out/"red.nk"
            source.write_text(IMPORTS+refusal(3)+MAIN)
            result=run([a.cli,"run",str(source),"--arena-words","7"],check=False)
            assert result.returncode==0 and result.stdout.strip()=="42",(result.returncode,result.stderr)
            return
        source_text=EXAMPLE.read_text()
        assert source_text.count(ENTRY)==1
        base=source_text.split(ENTRY)[0]
        assert a.native and a.native.is_file()
        for profile in ("release","debug"):
            for name,budget,scenario,faults,expected,allocs in CASES:
                text=source_text if scenario is None else base+TESTS+scenario+MAIN
                source=out/f"{name}-{profile}.nk";source.write_text(text)
                rust=out/f"{name}-{profile}-rust.wasm"
                if faults:
                    run([a.cli,"build",str(source),"--profile",profile,"-o",str(rust)])
                else:
                    result=run([a.cli,"run",str(source),"--profile",profile,"--arena-words",str(budget),"--emit-wasm",str(rust)])
                    assert result.stdout.strip()=="42",(name,profile,result.stdout,result.stderr)
                native=out/f"{name}-{profile}-native.wasm"
                result=invoke(a.native,"@core-"+profile,text,[("alloc::words",WORDS)])
                assert result.returncode==0 and result.stdout and not result.stderr,(name,profile,result.returncode,result.stderr)
                native.write_bytes(result.stdout)
                if profile=="release" and a.baseline:
                    before=invoke(a.baseline,"@core-release",text,[("alloc::words",WORDS)])
                    assert before.returncode==0 and not before.stderr and before.stdout==result.stdout,(name,"prior Native Release bytes")
                if a.runner and not faults:
                    loaded=run([str(a.runner),"--run-wasm",str(native),"--arena-words",str(budget)])
                    assert loaded.stdout.strip()=="42",(name,profile,loaded.stdout,loaded.stderr)

                artifacts=(rust,native)
                for path in artifacts:
                    run(["wasm-tools","validate","--features=wasm1,multi-value",str(path)])
                    wat=run(["wasm-tools","print",str(path)]).stdout
                    assert all(x not in wat for x in ("(memory ","(global ","(table ","call_indirect")), (name,profile,path)
                    assert "(import " in wat and '"natk.storage.v1"' in wat,(name,profile,path)
                    result=run(["node","--input-type=module","-e",NODE,str(path),str(budget),json.dumps(faults),json.dumps(expected),json.dumps(allocs)],cwd=ROOT)
                    print("PASS",name,profile,path.stem.split("-")[-1],result.stdout.strip(),flush=True)
    print("INTERNAL_WORD_SLAB_GREEN",len(CASES)*4,"actual Rust/Native Release/Debug browser-backing runs")
if __name__=="__main__":main()

// Actual Native compiler, deterministic host-read budget and exact output.
import assert from "node:assert/strict";
import {spawnSync} from "node:child_process";
import fs from "node:fs/promises";
import {createBacking} from "../playground/host.mjs";
const [commandPath,rawPath,priorRawPath]=process.argv.slice(2);
if(!commandPath||!rawPath)throw Error("usage: node tools/test_native_linked_callable.mjs COMMAND.wasm RAW.wasm [prior-0cda092.wasm]");
function frame(name,source){const b=Buffer.from(source);return Buffer.concat([Buffer.from(name+"\n"+b.length+"\n"),b,Buffer.from("\n@\n")]);}
function observe(mod,data,success=true){
 const host=createBacking(new Uint8Array(data)),counts={};
 const imports=Object.fromEntries(Object.entries(host.imports).map(([abi,fs])=>[abi,Object.fromEntries(Object.entries(fs).map(([name,fn])=>[name,(...args)=>{counts[name]=(counts[name]||0)+1;return fn(...args); }]))]));
 const status=new WebAssembly.Instance(mod,imports).exports._start();
 const {wasm,diagnostics}=host.finish();if(success){assert.equal(status,0n);assert(wasm&&WebAssembly.validate(wasm));}else{assert(status!==0n);assert(!wasm);}
 return {status,wasm,diagnostics,counts};
}
const filenames=["std/io/input","alloc/words","bootstrap/unicode","bootstrap/lexer","bootstrap/lexer_input","bootstrap/parser","bootstrap/syntax","bootstrap/module_parser","bootstrap/resolve","bootstrap/typed_contract","bootstrap/layout","bootstrap/signatures"];
const modules=await Promise.all(filenames.map(async p=>[p.replaceAll("/","::"),await fs.readFile((p.startsWith("bootstrap/")?"":"library/")+p+".nk")]));
const guest=`
use alloc::words::Provider;
use alloc::words::ProviderResult;
use alloc::words::Block;
use alloc::words::BlockResult;
use alloc::words::Closing;
use alloc::words::Status;
use alloc::words::open;
use alloc::words::allocate;
use alloc::words::push;
use alloc::words::set;
use alloc::words::truncate;
use alloc::words::close;
use alloc::words::finish;
use bootstrap::resolve::ordinary_callable_link;
use bootstrap::signatures::link_ordinary_callables;
use bootstrap::signatures::placed_or_linked_callable;
fn put(b:&mut Block,v:u64)->bool{match push(&mut b,v){Status::Ok=>{return true;},Status::Err(e)=>{return false;},}}
fn change(b:&mut Block,i:u64,v:u64)->bool{match set(&mut b,i,v){Status::Ok=>{return true;},Status::Err(e)=>{return false;},}}
fn cut(b:&mut Block,n:u64)->bool{match truncate(&mut b,n){Status::Ok=>{return true;},Status::Err(e)=>{return false;},}}
fn sym(b:&mut Block,k:u64,kind:u64,link:u64)->bool{return put(&mut b,k)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,kind)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,link);}
fn row(b:&mut Block,k:u64,a:u64,c:u64,d:u64,e:u64,f:u64,flags:u64)->bool{return put(&mut b,k)&&put(&mut b,a)&&put(&mut b,c)&&put(&mut b,d)&&put(&mut b,e)&&put(&mut b,f)&&put(&mut b,flags)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,0);}
fn check(symbols:&mut Block,sigs:&mut Block)->u64{
 let max:u64=18446744073709551615;let placed:u64=4611686018427387904;let pending:u64=9223372036854775808;
 if !sym(&mut symbols,2,60,0)||!sym(&mut symbols,2,63,0)||!sym(&mut symbols,5,60,123)||!sym(&mut symbols,2,64,0)||!sym(&mut symbols,2,60,0){return 90;}
 if !row(&mut sigs,1,0,0,0,0,0,pending)||!row(&mut sigs,2,0,0,0,0,0,0)||!row(&mut sigs,1,1,0,0,0,0,8)||!row(&mut sigs,1,1,0,0,0,0,0)||!row(&mut sigs,1,0,0,0,0,0,placed)||!row(&mut sigs,4,4,0,0,0,0,0)||!row(&mut sigs,5,55,0,10,20,4,0)||!row(&mut sigs,1,2,0,0,0,0,4){return 91;}
 if !link_ordinary_callables(&mut symbols,&sigs){return 101;}
 if ordinary_callable_link(&symbols,0)!=1||ordinary_callable_link(&symbols,1)!=4||ordinary_callable_link(&symbols,2)!=max||ordinary_callable_link(&symbols,3)!=max||ordinary_callable_link(&symbols,4)!=0{return 102;}
 if placed_or_linked_callable(&symbols,&sigs,55,0,10,20)!=4||placed_or_linked_callable(&symbols,&sigs,55,0,11,20)!=0||placed_or_linked_callable(&symbols,&sigs,55,1,10,20)!=3{return 103;}
 // Invalid nonzero link is never treated as unlinked. Includes wrong
 // symbol, parameter row, wrong flags, out-of-range and sentinel.
 if !change(&mut symbols,9,4)||placed_or_linked_callable(&symbols,&sigs,55,0,10,20)!=max{return 104;}
 if !change(&mut symbols,9,2)||placed_or_linked_callable(&symbols,&sigs,55,0,10,20)!=max{return 105;}
 if !change(&mut symbols,9,5)||placed_or_linked_callable(&symbols,&sigs,55,0,10,20)!=max{return 106;}
 if !change(&mut symbols,9,100)||placed_or_linked_callable(&symbols,&sigs,55,0,10,20)!=max{return 107;}
 if !change(&mut symbols,9,max)||placed_or_linked_callable(&symbols,&sigs,55,0,10,20)!=max{return 108;}
 if !change(&mut symbols,9,1)||!row(&mut sigs,1,0,0,0,0,0,0)||placed_or_linked_callable(&symbols,&sigs,55,0,11,20)!=0{return 109;}
 if !change(&mut symbols,19,3)||placed_or_linked_callable(&symbols,&sigs,55,1,10,20)!=max||!change(&mut symbols,19,4){return 116;}
 // Placement flag updates are read from the original row, not cached.
 if !change(&mut sigs,6,0)||placed_or_linked_callable(&symbols,&sigs,55,0,10,20)!=0||!change(&mut sigs,6,pending)||placed_or_linked_callable(&symbols,&sigs,55,0,10,20)!=4{return 117;}
 // A second installation with already linked metadata rejects; a zero
 // legacy link retains the exact old scan; invalid associated metadata
 // must not become a declaration link.
 if link_ordinary_callables(&mut symbols,&sigs){return 110;}
 if !change(&mut symbols,9,0)||placed_or_linked_callable(&symbols,&sigs,55,0,11,20)!=0{return 111;}
 if placed_or_linked_callable(&symbols,&sigs,55,2,10,20)!=max||placed_or_linked_callable(&symbols,&sigs,55,3,10,20)!=max||placed_or_linked_callable(&symbols,&sigs,55,4,10,20)!=max{return 112;}
 // Duplicate fresh registry is not accepted even if the first original
 // row is valid. A partial trailing row is never linked.
 if !change(&mut symbols,9,0)||!change(&mut symbols,19,0)||link_ordinary_callables(&mut symbols,&sigs)||ordinary_callable_link(&symbols,0)!=1{return 113;}
 if !cut(&mut sigs,96)||!put(&mut sigs,1)||!change(&mut symbols,9,0)||!change(&mut symbols,19,0)||link_ordinary_callables(&mut symbols,&sigs)||ordinary_callable_link(&symbols,0)!=0{return 114;}
 if !cut(&mut sigs,96)||!link_ordinary_callables(&mut symbols,&sigs)||ordinary_callable_link(&symbols,0)!=1{return 115;}
 return 42;
}
fn work(p:&Provider,symbols:&mut Block)->u64{match allocate(&p,108){BlockResult::Ok(b)=>{let mut x:Block=b;let n:u64=check(&mut symbols,&mut x);close(x);return n;},BlockResult::Err(e)=>{return e;},}}
fn start(p:&Provider)->u64{match allocate(&p,50){BlockResult::Ok(b)=>{let mut x:Block=b;let n:u64=work(&p,&mut x);close(x);return n;},BlockResult::Err(e)=>{return e;},}}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn main()->u64{match open(){ProviderResult::Ok(p)=>{let v:u64=start(&p);return v+settle(p);},ProviderResult::Err(e)=>{return e;},}}
`;
for(const profile of ["@core-release","@core-debug"]){
 const data=Buffer.concat([frame(profile,guest),...modules.map(([n,s])=>frame(n,s))]);
 const r=spawnSync("wasmtime",["run",commandPath],{input:data,maxBuffer:10*1024*1024,timeout:180000});
 assert.equal(r.status,0,"compile "+r.stderr.toString());assert.equal(r.stderr.length,0);
 const compiled=new WebAssembly.Module(r.stdout);
 for(const [fault,expected] of [["none",42n],["set",101n],["get",102n],["kind",101n]]){
  const host=createBacking(new Uint8Array());let symbols,sigs,installed=false;
  // Deliberate injected Err on a legal checked host address, not a
  // claimed stock backing failure. Never manufacture a successful read.
  const imports=Object.fromEntries(Object.entries(host.imports).map(([abi,funcs])=>[abi,Object.fromEntries(Object.entries(funcs).map(([name,fn])=>[name,(...args)=>{
   if(name==="block_set"&&args[0]===symbols&&args[1]===9n&&fault==="set")return [1n,1n,args[0]];
   const result=fn(...args);
   if(name==="block_alloc"&&result[0]===0n){if(args[1]===50n)symbols=result[1];if(args[1]===108n)sigs=result[1];}
   if(name==="block_set"&&args[0]===symbols&&args[1]===9n&&args[2]===1n)installed=true;
   if(name==="block_get"&&fault==="get"&&installed&&args[0]===symbols&&args[1]===9n)return [1n,1n,args[0]];
   if(name==="block_get"&&fault==="kind"&&args[0]===sigs&&args[1]===0n)return [1n,1n,args[0]];
   return result;
  }]))]));
  const result=new WebAssembly.Instance(compiled,imports).exports._start();host.finish();
  assert.equal(result,expected,profile+" "+fault+" exact link/corruption/placement/fallback");
  console.log(profile,"direct",fault,result.toString());
 }
}
const n=32;
const source=Array.from({length:n},(_,i)=>"fn h"+i+"(x:u64)->u64{return x+1;}\n").join("")+"fn main()->u64{"+Array.from({length:n},(_,i)=>"let v"+i+":u64=h"+i+"("+(i?"v"+(i-1):"0")+");").join("")+"return v"+(n-1)+";}";
const mod=await WebAssembly.compile(await fs.readFile(rawPath));
const observed=observe(mod,frame("@core-release",source));
assert.equal(new WebAssembly.Instance(new WebAssembly.Module(observed.wasm)).exports._start(),32n);
console.log("scale32",JSON.stringify(observed.counts));
// Deterministic budget, selected from the exact frozen baseline and not a
// wall-clock time assertion. The bound will be justified in plan evidence.
assert(observed.counts.block_get<100000,"ordinary direct calls must not scan the full registry");
// Actual source lookup, not hand-constructed registry alone. Alias names
// resolve to the exact defining symbol, and a local shadows the callable.
const prefix="use alpha::pick as one; use beta::pick as two; fn pick()->u64{return 7;}";
const alpha=frame("alpha","pub fn pick()->u64{return 11;}");
const beta=frame("beta","pub fn pick()->u64{return 13;}");
const sources=[];
for(const profile of ["@core-release","@core-debug"]){
 const valid=Buffer.concat([frame(profile,prefix+"fn main()->u64{return one()+two()+pick();}"),alpha,beta]);
 const invalid=Buffer.concat([frame(profile,prefix+"fn main()->u64{let one:u64=5;return one();}"),alpha,beta]);
 const good=observe(mod,valid),bad=observe(mod,invalid,false);
 assert.equal(new WebAssembly.Instance(new WebAssembly.Module(good.wasm)).exports._start(),31n);
 console.log(profile,"alias exact31, shadow rejected",bad.status.toString());
 sources.push([valid,true,good],[invalid,false,bad]);
}
if(priorRawPath){
 const prior=await WebAssembly.compile(await fs.readFile(priorRawPath));
 for(const [data,success,current] of sources){
  const old=observe(prior,data,success);
  assert.equal(current.status,old.status);assert.deepEqual(current.wasm,old.wasm);assert.deepEqual(current.diagnostics,old.diagnostics);
 }
 for(const profile of ["@core-release","@core-debug"]){
  const old=observe(prior,frame(profile,source)),current=observe(mod,frame(profile,source));
  assert.deepEqual(current.wasm,old.wasm);assert.deepEqual(current.diagnostics,old.diagnostics);
  console.log(profile, "block_get",old.counts.block_get,"->",current.counts.block_get);
 }
}

// Native compiler internal lookup: exact immutable proven-row length-call
// regression. No backing/ABI changes; compile and execute real guest code.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import {performance} from 'node:perf_hooks';
import {createBacking} from '../playground/host.mjs';
const [compilerPath,ownershipPath='bootstrap/ownership.nk',baselinePath]=process.argv.slice(2);
if(!compilerPath)throw Error('usage: node tools/test_native_local_lookup.mjs COMPILER.wasm [ownership.nk] [baseline-9fa25ed.wasm]');
const compiler=await WebAssembly.compile(await fs.readFile(compilerPath));
const modules=await Promise.all([
 ['alloc::words','library/alloc/words.nk'],
 ['bootstrap::ownership',ownershipPath],
 ['std::io::input','library/std/io/input.nk'],
].map(async ([n,p])=>[n,await fs.readFile(p)]));
function frame(name,source){const b=Buffer.from(source);return Buffer.concat([Buffer.from(name+'\n'+b.length+'\n'),b,Buffer.from('\n@\n')]);}
function compile(source,profile){
 const data=Buffer.concat([frame(profile,source),...modules.map(([n,s])=>frame(n,s))]);
 const host=createBacking(new Uint8Array(data));
 const vm=new WebAssembly.Instance(compiler,host.imports);
 const status=vm.exports._start();const {wasm}=host.finish();
 if(status!==0n){const a=Number((status>>10n)&134217727n),b=Number((status>>37n)&134217727n);throw Error('compile status '+String(status&1023n)+' '+a+'..'+b+' '+data.subarray(a,b).toString());}
 assert(wasm&&WebAssembly.validate(wasm));return wasm;
}
const source=`
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use alloc::words::Provider;
use alloc::words::ProviderResult;
use alloc::words::Block;
use alloc::words::BlockResult;
use alloc::words::Closing;
use alloc::words::Status;
use alloc::words::open;
use alloc::words::allocate;
use alloc::words::push;
use alloc::words::close;
use alloc::words::finish;
use bootstrap::ownership::find_local;
use bootstrap::ownership::local_field;
fn put(b:&mut Block,v:u64)->bool{match push(&mut b,v){Status::Ok=>{return true;},Status::Err(e)=>{return false;},}}
fn row(b:&mut Block,state:u64,a:u64,z:u64,depth:u64)->bool{
    return put(&mut b,state)&&put(&mut b,a)&&put(&mut b,z)&&put(&mut b,1)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,depth)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,0);
}
fn check(s:&Input,b:&mut Block)->u64{
    let max:u64=18446744073709551615;
    // Moved, shared transfer and mutable transfer all retain lexical identity.
    // Equal-depth tie keeps earliest active row. Inactive/malformed name spans
    // are ignored. A trailing incomplete row has a plausible name and depth.
    if !row(&mut b,2,0,1,1)||!row(&mut b,3,2,3,2)||!row(&mut b,4,0,1,2)||!row(&mut b,0,0,1,9)||!row(&mut b,1,100,101,9){return 90;}
    if !put(&mut b,1)||!put(&mut b,0)||!put(&mut b,1)||!put(&mut b,1)||!put(&mut b,0)||!put(&mut b,0)||!put(&mut b,99){return 91;}
    if put(&mut b,123){return 92;}
    if find_local(&s,&b,0,1)!=1{return 101;}
    if find_local(&s,&b,4,5)!=max{return 102;}
    if find_local(&s,&b,0,max)!=max{return 103;}
    // External API must still refuse an incomplete row and invalid fields.
    if local_field(&b,5,0)!=max||local_field(&b,max,0)!=max||local_field(&b,1,11)!=max{return 104;}
    return 42;
}
fn work(s:&Input,p:&Provider)->u64{
    match allocate(&p,62){BlockResult::Ok(b)=>{let mut x:Block=b;let n:u64=check(&s,&mut x);close(x);return n;},BlockResult::Err(e)=>{return 90+e;},}
}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn with_input(s:&Input)->u64{match open(){ProviderResult::Ok(p)=>{let n:u64=work(&s,&p);return n+settle(p);},ProviderResult::Err(e)=>{return e;},}}
fn main()->u64{match acquire(){Open::Ok(s)=>{let n:u64=with_input(&s);release(s);return n;},Open::Err(e)=>{return e;},}}
`;
function execute(wasm,fault=false){
 const host=createBacking(new TextEncoder().encode('a a b'));
 const counts={}; const getIndices=[];
 const imports=Object.fromEntries(Object.entries(host.imports).map(([abi,funcs])=>[abi,Object.fromEntries(Object.entries(funcs).map(([name,fn])=>[name,(...args)=>{
  counts[name]=(counts[name]||0)+1;
  const result=fn(...args);
  if(name==='block_get'){
    getIndices.push(Number(args[1]));
    // Adversarial valid-index host fault (NOT a legal failure of the stock
    // backing): retain exact ABI tag/owner, check missing sentinel handling.
    if(fault&&args[1]===12n)return [1n,1n,args[0]];
  }
  return result;
 }]))]));
 const vm=new WebAssembly.Instance(new WebAssembly.Module(wasm),imports);
 const result=vm.exports._start();host.finish();return {result,counts,getIndices};
}
const measurements=[];
for(const profile of ['@core-release','@core-debug']){
 const wasm=compile(source,profile);
 const normal=execute(wasm);
 assert.equal(normal.result,42n,profile+' malformed/capacity/lookup semantics');
 assert.equal(normal.counts.block_get,51,profile+' checked actual reads');
 assert(normal.getIndices.every(i=>i<55),'partial row must not reach get');
 const fault=execute(wasm,true);
 assert.equal(fault.result,101n,profile+' explicit simulated read error preserves checked sentinel result');
 assert.equal(fault.counts.block_get,17,profile+' same read path on fault');
 console.log(profile,'normal',normal.result.toString(),'block_len',normal.counts.block_len,'block_get',normal.counts.block_get,'fault',fault.result.toString(),fault.counts.block_len);
 measurements.push([profile,normal.counts.block_len,fault.counts.block_len]);
}
for(const [profile,normal,fault] of measurements){
 assert.equal(normal,6,profile+' count once for each find_local and retain three public guards');
 assert.equal(fault,1,profile+' preserve error without repeated row length checks');
}


// Optional exact prior-compiler paired regression. Explicit prior artifact
// is required; no new compiler build or host ABI in the measurement.
if(baselinePath){
    const baseline=await WebAssembly.compile(await fs.readFile(baselinePath));
    const workloads=[
      ['sieve',1501,Buffer.concat([frame('@core-release',await fs.readFile('examples/codes/sieve-of-eratosthenes.nk'))])],
      ['associated',100,Buffer.concat([frame('@core-release',await fs.readFile('natk-core/tests/fixtures/trait-foundation/associated-projection.nk'))])],
      ['word-slab',54815,Buffer.concat([frame('@core-release',await fs.readFile('examples/codes/word-slab.nk')),frame('alloc::words',await fs.readFile('library/alloc/words.nk'))])],
    ];
    for(const [n,delta] of [[8,2672],[16,10720],[32,42944]]){
      const source=Array.from({length:n},(_,i)=>`fn h${i}(x:u64)->u64{return x+1;}\n`).join('')+'fn main()->u64{'+Array.from({length:n},(_,i)=>`let v${i}:u64=h${i}(${i?'v'+(i-1):'0'});`).join('')+`return v${n-1};}`;
      workloads.push(['scale-'+n,delta,frame('@core-release',source)]);
    }
    function observe(mod,data){
      const host=createBacking(new Uint8Array(data)),counts={};
      const imports=Object.fromEntries(Object.entries(host.imports).map(([abi,funcs])=>[abi,Object.fromEntries(Object.entries(funcs).map(([name,fn])=>[name,(...args)=>{
        counts[name]=(counts[name]||0)+1;return fn(...args);
      }]))]));
      const instance=new WebAssembly.Instance(mod,imports);
      const start=performance.now(),status=instance.exports._start(),ms=performance.now()-start;
      const {wasm,diagnostics}=host.finish();
      assert.equal(status,0n);assert(wasm&&WebAssembly.validate(wasm));
      return {wasm,diagnostics,counts,ms};
    }
    for(const [label,delta,data] of workloads){
      const old=observe(baseline,data),current=observe(compiler,data);
      assert.deepEqual(current.wasm,old.wasm,label+' output');
      assert.deepEqual(current.diagnostics,old.diagnostics,label+' diagnostics');
      assert.deepEqual(current.counts,{...old.counts,block_len:old.counts.block_len-delta},label+' exact predicted host count delta');
      const times=[[],[]],mods=[baseline,compiler],ref=[old,current];
      for(let i=0;i<5;i++)for(const j of i%2?[1,0]:[0,1]){
        const r=observe(mods[j],data);assert.deepEqual(r.wasm,ref[j].wasm);assert.deepEqual(r.counts,ref[j].counts);times[j].push(r.ms);
      }
      const median=t=>t.slice().sort((a,b)=>a-b)[2];
      console.log(JSON.stringify({label,inputBytes:data.length,artifactBytes:old.wasm.length,hostBefore:Object.values(old.counts).reduce((x,y)=>x+y,0),hostAfter:Object.values(current.counts).reduce((x,y)=>x+y,0),blockLenBefore:old.counts.block_len,blockLenAfter:current.counts.block_len,removed:delta,mediansMs:times.map(median),timingsMs:times}));
    }
}

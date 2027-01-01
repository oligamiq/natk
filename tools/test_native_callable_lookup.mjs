// Actual compiler-private signature lookup, including malformed partial
// storage, exact placement callsite selection, and checked host get fault.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import {spawnSync} from 'node:child_process';
import {performance} from 'node:perf_hooks';
import {createBacking} from '../playground/host.mjs';
const [commandPath,baselinePath,rawPath]=process.argv.slice(2);
if(!commandPath)throw Error('usage: node tools/test_native_callable_lookup.mjs COMMAND.wasm [prior-0d42bf7-raw.wasm current-raw.wasm]');
const filenames=[
 'std/io/input','alloc/words','bootstrap/unicode','bootstrap/lexer','bootstrap/lexer_input',
 'bootstrap/parser','bootstrap/syntax','bootstrap/module_parser','bootstrap/resolve',
 'bootstrap/typed_contract','bootstrap/layout','bootstrap/signatures',
];
const modules=await Promise.all(filenames.map(async p=>[p.replaceAll('/','::'),await fs.readFile((p.startsWith('bootstrap/')?'':'library/')+p+'.nk')]));
function frame(name,source){const b=Buffer.from(source);return Buffer.concat([Buffer.from(name+'\n'+b.length+'\n'),b,Buffer.from('\n@\n')]);}
function compile(source,profile){
 const data=Buffer.concat([frame(profile,source),...modules.map(([n,s])=>frame(n,s))]);
 const r=spawnSync('wasmtime',['run',commandPath],{input:data,maxBuffer:10*1024*1024,timeout:180000});
 assert.equal(r.status,0,'compile '+r.stderr.toString());
 assert.equal(r.stderr.length,0);
 assert(r.stdout?.length&&WebAssembly.validate(r.stdout));return r.stdout;
}
const source=`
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
use bootstrap::signatures::placed_or_callable;
use bootstrap::signatures::record_field;
fn put(b:&mut Block,v:u64)->bool{match push(&mut b,v){Status::Ok=>{return true;},Status::Err(e)=>{return false;},}}
fn row(b:&mut Block,k:u64,a:u64,c:u64,d:u64,e:u64,f:u64,flags:u64)->bool{
 return put(&mut b,k)&&put(&mut b,a)&&put(&mut b,c)&&put(&mut b,d)&&put(&mut b,e)&&put(&mut b,f)&&put(&mut b,flags)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,0)&&put(&mut b,0);
}
fn check(b:&mut Block)->u64{
 let max:u64=18446744073709551615;let placed:u64=4611686018427387904;let has_placed:u64=9223372036854775808;
 // Ignore parameter, generic, and placement-only callable. First ordinary
 // declaration wins; a matching exact placement callsite may override it.
 if !row(&mut b,2,77,0,0,0,0,0)||!row(&mut b,1,77,0,0,0,0,8)||!row(&mut b,1,77,0,0,0,0,placed)||!row(&mut b,1,77,0,0,0,0,has_placed)||!row(&mut b,1,77,0,0,0,0,0){return 90;}
 if !row(&mut b,4,2,3,0,0,0,0)||!row(&mut b,5,55,77,10,20,2,0)||!row(&mut b,5,55,77,30,40,0,0){return 91;}
 // Full capacity with plausible but incomplete final row.
 if !put(&mut b,1)||!put(&mut b,99)||!put(&mut b,0)||!put(&mut b,0)||!put(&mut b,0)||!put(&mut b,0)||!put(&mut b,0){return 92;}
 if put(&mut b,123){return 93;}
 if placed_or_callable(&b,55,77,10,20)!=2{return 101;}
 if placed_or_callable(&b,55,77,11,20)!=3{return 102;}
 if placed_or_callable(&b,55,99,10,20)!=max{return 103;}
 if placed_or_callable(&b,55,77,30,40)!=3{return 104;}
 if record_field(&b,8,0)!=max||record_field(&b,max,0)!=max||record_field(&b,1,12)!=max{return 105;}
 return 42;
}
fn work(p:&Provider)->u64{match allocate(&p,103){BlockResult::Ok(b)=>{let mut x:Block=b;let n:u64=check(&mut x);close(x);return n;},BlockResult::Err(e)=>{return e;},}}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn main()->u64{match open(){ProviderResult::Ok(p)=>{let v:u64=work(&p);return v+settle(p);},ProviderResult::Err(e)=>{return e;},}}
`;
function runGuest(wasm,fault=false){
 const host=createBacking(new Uint8Array()),counts={},indices=[];
 const imports=Object.fromEntries(Object.entries(host.imports).map(([abi,funcs])=>[abi,Object.fromEntries(Object.entries(funcs).map(([name,fn])=>[name,(...args)=>{
    counts[name]=(counts[name]||0)+1;const result=fn(...args);
    if(name==='block_get'){
        indices.push(Number(args[1]));
        // Fault simulation only, not a legal stock backing failure.
        if(fault&&args[1]===36n)return [1n,1n,args[0]];
    }
    return result;
 }]))]));
 const result=new WebAssembly.Instance(new WebAssembly.Module(wasm),imports).exports._start();
 host.finish();return {result,counts,indices};
}
const measurements=[];
for(const profile of ['@core-release','@core-debug']){
 const wasm=compile(source,profile),normal=runGuest(wasm),fault=runGuest(wasm,true);
 assert.equal(normal.result,42n,profile+' exact callsite/ordinary fallback/tie/partial');
 assert.equal(fault.result,101n,profile+' checked get sentinel, never fabricate placement');
 assert(normal.indices.every(i=>i<96)&&fault.indices.every(i=>i<96),'partial row must never reach checked get');
 console.log(profile,'normal',normal.result.toString(),'block_len',normal.counts.block_len,'block_get',normal.counts.block_get,'fault',fault.result.toString(),fault.counts.block_len,fault.counts.block_get);
 measurements.push([profile,normal.counts,fault.counts]);
}
for(const [profile,normal,fault] of measurements){
 // Prior exact scan counted 132 length calls, 42 of which are the
 // three guarded fields inside the four completed-row outer scans.
 // Nested placed-callsite and public guards still execute.
 assert.equal(normal.block_get,95,profile+" exact checked get path");
 assert.equal(fault.block_get,11,profile+" exact fault get path");
 assert.equal(normal.block_len,90,profile+' checked completed-row length calls');
 assert.equal(fault.block_len,1,profile+' one complete-row bound on sentinel path');
}

// Optional paired actual baseline compiler, never a CI timing assertion.
if(baselinePath||rawPath){
    assert(baselinePath&&rawPath,'explicit prior and current raw compilers required');
    const mods=await Promise.all([baselinePath,rawPath].map(async p=>WebAssembly.compile(await fs.readFile(p))));
    const workloads=[
      ['sieve',18,frame('@core-release',await fs.readFile('examples/codes/sieve-of-eratosthenes.nk'))],
      ['associated',0,frame('@core-release',await fs.readFile('natk-core/tests/fixtures/trait-foundation/associated-projection.nk'))],
      ['word-slab',26190,Buffer.concat([frame('@core-release',await fs.readFile('examples/codes/word-slab.nk')),frame('alloc::words',await fs.readFile('library/alloc/words.nk'))])],
    ];
    for(const [n,delta] of [[8,972],[16,3672],[32,14256]]){
      const text=Array.from({length:n},(_,i)=>`fn h${i}(x:u64)->u64{return x+1;}\n`).join('')+'fn main()->u64{'+Array.from({length:n},(_,i)=>`let v${i}:u64=h${i}(${i?'v'+(i-1):'0'});`).join('')+`return v${n-1};}`;
      workloads.push(['scale-'+n,delta,frame('@core-release',text)]);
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
      const old=observe(mods[0],data),current=observe(mods[1],data);
      assert.deepEqual(current.wasm,old.wasm,label+' output');
      assert.deepEqual(current.diagnostics,old.diagnostics,label+' diagnostics');
      assert.deepEqual(current.counts,{...old.counts,block_len:old.counts.block_len-delta},label+' exact predicted host count delta');
      const times=[[],[]],ref=[old,current];
      for(let i=0;i<5;i++)for(const j of i%2?[1,0]:[0,1]){
        const r=observe(mods[j],data);assert.deepEqual(r.wasm,ref[j].wasm);assert.deepEqual(r.counts,ref[j].counts);times[j].push(r.ms);
      }
      const median=t=>t.slice().sort((a,b)=>a-b)[2];
      console.log(JSON.stringify({label,inputBytes:data.length,artifactBytes:old.wasm.length,hostBefore:Object.values(old.counts).reduce((x,y)=>x+y,0),hostAfter:Object.values(current.counts).reduce((x,y)=>x+y,0),blockLenBefore:old.counts.block_len,blockLenAfter:current.counts.block_len,removed:delta,mediansMs:times.map(median),timingsMs:times}));
    }
}

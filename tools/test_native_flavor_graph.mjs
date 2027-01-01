// Actual Native compiler analysis work, not modeled or wall-clock gating.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {performance} from 'node:perf_hooks';
import {createBacking} from '../playground/host.mjs';
const [compilerPath, probePath, baselinePath]=process.argv.slice(2);
if(!compilerPath) throw Error('usage: node tools/test_native_flavor_graph.mjs COMPILER.wasm [PROBE.wasm] [BASELINE.wasm]');
const compiler=new WebAssembly.Module(fs.readFileSync(compilerPath));
const baseline=baselinePath?new WebAssembly.Module(fs.readFileSync(baselinePath)):null;
const frame=(name,src)=>Buffer.from(name+'\n'+Buffer.byteLength(src)+'\n'+src+'\n@\n');
const head=`
resource Input;
#[noncopy] enum Open{Ok(Input),Err(u64)}
#[host(input_open)] extern fn open()->Open;
#[host(input_len)] #[flavor(stable_read,s,trusted_abi)] #[flavor_cost(core_memoryless,8,1)] extern fn size(s:&Input)->u64;
#[host(input_byte)] extern fn byte(s:&Input,index:u64)->u64;
#[host(input_close)] extern fn close(s:Input);
`;
const wrapper=i=>`#[flavor(stable_read,s,verified)] fn w${i}(s:&Input)->u64{return ${i?'w'+(i-1):'size'}(&s);}`;
function chain(n,reverse){
  const order=Array.from({length:n},(_,i)=>i);if(reverse)order.reverse();
  return head+order.map(wrapper).join('\n')+`\nfn main()->u64{match open(){Open::Ok(s)=>{let a:u64=w${n-1}(&s);let b:u64=w${n-1}(&s);close(s);return a+b;},Open::Err(e)=>{return e;},}}`;
}
function execute(module,bytes){
  const b=createBacking(new Uint8Array(bytes)),counts={};
  const imports=Object.fromEntries(Object.entries(b.imports).map(([abi,f])=>[abi,Object.fromEntries(Object.entries(f).map(([name,fn])=>[name,(...a)=>{counts[name]=(counts[name]||0)+1;return fn(...a)}]))]));
  const start=performance.now();
  const status=new WebAssembly.Instance(module,imports).exports._start();
  const result=b.finish();
  const ms=performance.now()-start;
  return {status,counts,ms,...result,calls:Object.values(counts).reduce((a,b)=>a+b,0)};
}
function compile(src,modules=[],marker=''){
  const bytes=Buffer.concat([frame(marker,src),...modules.map(([name,source])=>frame(name,source))]);
  const result=execute(compiler,bytes);
  if(baseline){
    const before=execute(baseline,bytes);
    assert.equal(result.status,before.status,'exact prior packed diagnostic/status');
    assert.equal(!!result.wasm,!!before.wasm,'same publication boundary');
    if(result.wasm)assert(Buffer.from(result.wasm).equals(Buffer.from(before.wasm)),'exact prior artifact bytes');
  }
  return result;
}
function accepted(src,modules=[],marker=''){
  const r=compile(src,modules,marker);
  assert.equal(r.status,0n);assert(r.wasm&&WebAssembly.validate(r.wasm));
  const run=execute(new WebAssembly.Module(r.wasm),new Uint8Array(21));
  assert.equal(run.status,42n);
  return {r,run};
}
function rejected(src,modules=[]){
  const r=compile(src,modules);assert.notEqual(r.status,0n);assert(!r.wasm);
  return Number(r.status&1023n);
}
const plain=compile("fn main()->u64{42}");assert.equal(plain.status,0n);assert(plain.wasm&&WebAssembly.validate(plain.wasm));
assert.equal(execute(new WebAssembly.Module(plain.wasm),[]).status,42n);
const data=[];
for(const n of [4,8,16]){
  const f=accepted(chain(n,false)),r=accepted(chain(n,true));
  assert.equal(f.r.wasm.length,r.r.wasm.length);assert.equal(f.run.counts.input_len,2);assert.equal(r.run.counts.input_len,2);
  for(const [reverse,x] of [[false,f],[true,r]])console.log(JSON.stringify({n,reverse,artifactBytes:x.r.wasm.length,calls:x.r.calls,input_byte:x.r.counts.input_byte,block_get:x.r.counts.block_get,ms:Math.round(x.r.ms),runtime:String(x.run.status)}));
  data.push([n,f.r,r.r]);
}
// Test valid and refused graphs before the performance assertion.
const original=chain(8,true);
assert.equal(rejected(original.replace('return size(&s);','return w7(&s);')),156,'cycle without certified leaf');
assert.equal(rejected(original.replace('return size(&s);','return size(&s)+1;')),156,'changed actual body');
assert.equal(rejected(original.replace('#[flavor(stable_read,s,trusted_abi)] #[flavor_cost(core_memoryless,8,1)]','')),156,'unproved leaf');
assert.equal(rejected(original.replace('#[flavor(stable_read,s,verified)] fn w3','fn w3')),156,'removed dependency guarantee');
const mixed=original.replace('fn main()', 'fn identity<T>(x:T)->T{return x;} fn main()')
  .replace('return a+b;', 'let v:bool=identity<bool>(true);if v{return identity<u64>(a+b);}return 0;');
accepted(mixed);
const shared=original.replace('fn w7(s:&Input)->u64{return w6(&s);}','fn w7(s:&Input)->u64{return w3(&s);}');
accepted(shared);
const profitable=original.replace('#[flavor(stable_read,s,verified)] fn w7','#[flavor(stable_read,s,verified)] #[flavor_cost(core_memoryless,8,1)] fn w7');
const opt=accepted(profitable),dbg=accepted(profitable,[],'@core-debug');
assert.equal(opt.run.counts.input_len,1);assert.equal(dbg.run.counts.input_len,2);
const expensive=accepted(profitable.replace('core_memoryless,8,1)] fn w7','core_memoryless,0,1)] fn w7'));
assert.equal(expensive.run.counts.input_len,2);
const library=fs.readFileSync(new URL('../library/std/io/input.nk',import.meta.url),'utf8');
const bridge=`use std::io::input::Input;
use std::io::input::length as base;
#[flavor(stable_read,s,verified)] pub fn inspect(s:&Input)->u64{return base(&s);}`;
const root=`use bridge::inspect;
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
fn main()->u64{match acquire(){Open::Ok(s)=>{let a:u64=inspect(&s);let b:u64=inspect(&s);release(s);return a+b;},Open::Err(e)=>{return e;},}}`;
accepted(root,[['bridge',bridge],['std::io::input',library]]);
assert.equal(rejected(root,[['bridge',bridge.replace('return base(&s);','return base(&s)+1;')],['std::io::input',library]]),156);
console.log('actual graph body/cycle/dependency/alias refusals and selected cost behavior verified');
if(probePath){
  const probe=new WebAssembly.Module(fs.readFileSync(probePath));
  for(const src of [original,profitable,mixed,original.replace('return size(&s);','return w7(&s);'),original.replace('return size(&s);','return size(&s)+1;')]){
    const r=execute(probe,frame('',src));assert.equal(r.status,42n,'tight and roomy signature table agree, no retained scratch');
  }
  console.log('actual tight-capacity and roomy signature table probe: 5 cases (including materialized generics)');
}
const [,forward,reverse]=data.at(-1);
assert(reverse.calls<=forward.calls*1.25,`reverse 16 repeated proof work: ${reverse.calls} vs ${forward.calls}`);
assert(reverse.counts.input_byte<=forward.counts.input_byte*1.25,`reverse 16 repeated source reads: ${reverse.counts.input_byte} vs ${forward.counts.input_byte}`);
console.log('bounded reverse declaration order proof work gate passed');
if(baseline)console.log('all exercised compiler outputs/statuses exactly match prior artifact');

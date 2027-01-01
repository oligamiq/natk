// Independently exercise the actual Native comparator against mutated final
// artifacts/trace rows. A test-only visibility change exposes the SAME
// implementation in a small compiler-built guest, no production bypass.
import fs from 'node:fs/promises';
import assert from 'node:assert/strict';
import path from 'node:path';
import {spawnSync} from 'node:child_process';
import {createBacking} from '../playground/host.mjs';
const [rawPath,commandPath,evidence]=process.argv.slice(2);
if(!rawPath||!commandPath||!evidence)throw Error('usage: node tools/test_native_web_callback_transition.mjs RAW.wasm WRAPPED.wasm NEW_EVIDENCE_DIR');
const src='fn add(a:u64,b:u64)->u64{a+b}fn main()->u64{return add(18446744073709551615,1);}';
const frame=(name,body)=>Buffer.concat([Buffer.from(name+'\n'+Buffer.byteLength(body)+'\n'),Buffer.from(body),Buffer.from('\n@\n')]);
const compiler=await WebAssembly.compile(await fs.readFile(rawPath));
function compile(mode){
 const h=createBacking(frame('@web-'+mode,src),{runtimeReporting:mode});
 const i=new WebAssembly.Instance(compiler,h.imports);assert.equal(i.exports._start(),0n);
 return h.finish();
}
const baseline=compile('stack'),callback=compile('callback');
assert.equal(baseline.runtimeSites.length,1);assert.equal(callback.runtimeSites.length,1);
const r=baseline.runtimeSites[0],after=callback.runtimeSites[0];
const rows=[0,1,0,1,0,2,r.functionIndex,r.offset,r.id,r.reason,r.start,r.end];
const root=`
use std::io::input::Input;
use std::io::input::Open;
use std::io::input::acquire;
use std::io::input::release;
use std::io::input::length;
use std::io::input::byte;
use alloc::words::Provider;
use alloc::words::Block;
use alloc::words::ProviderResult;
use alloc::words::BlockResult;
use alloc::words::Closing;
use alloc::words::Status;
use alloc::words::open;
use alloc::words::allocate;
use alloc::words::push;
use alloc::words::close;
use alloc::words::finish;
use bootstrap::artifact_verify::web_compare;
fn fill(s:&Input,b:&mut Block,at:u64,n:u64)->bool{
 let mut i:u64=0;while i<n{let value:u64=byte(&s,at+i);match push(&mut b,value){Status::Ok=>{},Status::Err(e)=>{return false;},}i=i+1;}return true;
}
fn compare(s:&Input,p:&Provider,a:&Block,b:&Block,start:u64,n:u64)->u64{
 match allocate(&p,n){BlockResult::Ok(owner)=>{let mut rows:Block=owner;let mut result:u64=2;
  if fill(&s,&mut rows,start,n){if web_compare(&a,&b,&mut rows){result=42;}else{result=0;}}
  close(rows);return result;},BlockResult::Err(e)=>{return 3;},}
}
fn load_b(s:&Input,p:&Provider,a:&Block,start:u64,n:u64,r:u64)->u64{
 match allocate(&p,n){BlockResult::Ok(owner)=>{let mut b:Block=owner;let mut result:u64=2;
  if fill(&s,&mut b,start,n){result=compare(&s,&p,&a,&b,start+n,r);}close(b);return result;},BlockResult::Err(e)=>{return 3;},}
}
fn load_a(s:&Input,p:&Provider,a:u64,b:u64,r:u64)->u64{
 match allocate(&p,a){BlockResult::Ok(owner)=>{let mut base:Block=owner;let mut result:u64=2;
  if fill(&s,&mut base,3,a){result=load_b(&s,&p,&base,3+a,b,r);}close(base);return result;},BlockResult::Err(e)=>{return 3;},}
}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn go(s:&Input)->u64{
 if length(&s)<3{return 2;}let a:u64=byte(&s,0);let b:u64=byte(&s,1);let r:u64=byte(&s,2);
 if a+b+r+3!=length(&s){return 2;}
 match open(){ProviderResult::Ok(p)=>{let result:u64=load_a(&s,&p,a,b,r);return result+settle(p);},ProviderResult::Err(e)=>{return 3;},}
}
fn main()->u64{match acquire(){Open::Ok(s)=>{let result:u64=go(&s);release(s);return result;},Open::Err(e)=>{return 3;},}}
`;
const repo=new URL('../',import.meta.url);
const files=[['alloc::words','library/alloc/words.nk'],['std::io::input','library/std/io/input.nk'],['bootstrap::artifact_verify','bootstrap/artifact_verify.nk'],['bootstrap::wasm_writer','bootstrap/wasm_writer.nk']];
const parts=[frame('',root)];
for(const [name,file] of files){
 let source=await fs.readFile(new URL(file,repo),'utf8');
 if(name==='bootstrap::artifact_verify'){
  const marker='\nfn web_compare(';
  assert.equal(source.split(marker).length,2);
  source=source.replace(marker,'\npub fn web_compare(');
 }
 parts.push(frame(name,source));
}
await fs.mkdir(evidence);
const bundle=Buffer.concat(parts);
await fs.writeFile(path.join(evidence,'comparator.nkb'),bundle,{flag:'wx'});
const build=spawnSync('wasmtime',['run',commandPath],{input:bundle,maxBuffer:4*1024*1024,timeout:300000});
assert.equal(build.status,0,build.stderr.toString());
const raw=build.stdout;assert(WebAssembly.validate(raw));
await fs.writeFile(path.join(evidence,'comparator.wasm'),raw,{flag:'wx'});
const checked=await WebAssembly.compile(raw);
function check(label,wasm,trace,result){
 assert(baseline.wasm.length<256&&wasm.length<256&&trace.length<256&&trace.every(x=>x>=0&&x<256));
 const bytes=Buffer.concat([Buffer.from([baseline.wasm.length,wasm.length,trace.length]),baseline.wasm,wasm,Buffer.from(trace)]);
 const h=createBacking(bytes),i=new WebAssembly.Instance(checked,h.imports);
 assert.equal(i.exports._start(),BigInt(result),label);h.finish();console.log(label,result);
}
check('exact compiler-owned transition',callback.wasm,rows,42);
const mutated=(offset,value)=>{const b=callback.wasm.slice();b[offset]=value;return b;};
check('wrong callback site ID',mutated(after.offset-3,2),rows,0);
check('wrong callback call index',mutated(after.offset-1,1),rows,0);
check('wrong cold fallback opcode',mutated(after.offset,1),rows,0);
const wrongReason=rows.slice();wrongReason[9]=2;check('wrong verified reason',callback.wasm,wrongReason,0);
const wrongOffset=rows.slice();wrongOffset[7]++;check('wrong original physical offset',callback.wasm,wrongOffset,0);
check('unlisted callback',callback.wasm,[0,1,0,0],0);
const importName=Buffer.from(callback.wasm).indexOf(Buffer.from('panic'));assert(importName>0);
check('wrong imported name',mutated(importName,120),rows,0);
console.log('NATIVE_WEB_CALLBACK_TRANSITION_ADVERSARIAL_GREEN');

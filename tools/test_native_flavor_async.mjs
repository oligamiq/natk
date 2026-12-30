// Actual native Ready-async compatibility: exact same Input ABI and
// checked synchronous declarations remain valid, without enabling an
// optimization whose continuation proof is not yet supported.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import {createBacking} from '../playground/host.mjs';
const [compilerPath]=process.argv.slice(2);
if(!compilerPath)throw Error('usage: node tools/test_native_flavor_async.mjs COMPILER.wasm');
const compiler=await WebAssembly.compile(await fs.readFile(compilerPath));
const src=`
resource Input;
#[noncopy] enum Open{Ok(Input),Err(u64)}
#[host(input_open)] extern fn open()->Open;
#[host(input_len)] extern fn size(s:&Input)->u64;
#[host(input_byte)] #[flavor(stable_read_keyed,s,k,trusted_abi)] #[flavor_cost(core_memoryless,12,1)] extern fn byte(s:&Input,k:u64)->u64;
#[host(input_close)] extern fn close(s:Input);
#[flavor(stable_read_keyed,s,k,verified)] #[flavor_cost(core_memoryless,12,1)]
fn read(s:&Input,k:u64)->u64{return byte(&s,k);}
fn duplicate(s:&Input)->u64{let a:u64=read(&s,0);let b:u64=read(&s,0);return a+b+size(&s);}
async fn consume(acquired:Open)->u64{match acquired{Open::Ok(s)=>{let v:u64=duplicate(&s);close(s);return v+2;},Open::Err(e)=>{return e;},}}
async fn main()->u64{let acquired:Open=open();return await consume(acquired);}
`;
function compile(source){
 const host=createBacking(Uint8Array.from(Buffer.from('\n'+Buffer.byteLength(source)+'\n'+source+'\n@\n')));
 const i=new WebAssembly.Instance(compiler,host.imports);const status=i.exports._start();
 return {status,...host.finish()};
}
const base=compile(src.replaceAll(/ #\[flavor_cost\([^\]]+\)\]/g,'').replaceAll(/#\[flavor\([^\]]+\)\]/g,''));
const annotated=compile(src);
assert.equal(base.status,0n);assert.equal(annotated.status,0n);
assert(base.wasm&&annotated.wasm&&WebAssembly.validate(annotated.wasm));
assert.deepEqual(base.wasm,annotated.wasm,'Ready async retains all original ordinary reads');
function run(bytes){
 const host=createBacking(Uint8Array.from(bytes));const i=new WebAssembly.Instance(new WebAssembly.Module(annotated.wasm),host.imports);
 const result=i.exports._start();host.finish();return result;
}
assert.equal(run([7,8,9]),19n);assert.throws(()=>run([]));
for(const bad of [
 src.replace('stable_read_keyed,s,k,trusted_abi','stable_read_keyed,s,k,verified'),
 src.replace('return byte(&s,k);','return byte(&s,0);'),
 src.replace('async fn consume','#[flavor(stable_read,acquired,verified)] async fn consume'),
]){
 const r=compile(bad);assert.notEqual(r.status,0n);assert(!r.wasm);
}
console.log('Native Ready async exact original Wasm, result and first trap; 3 forged claims rejected');

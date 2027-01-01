// Run actual Natk-authored compiler Wasm against checked Flavor contracts.
// Node is only the existing explicit backing; no Rust frontend compiles these
// fixtures. This first native boundary validates contracts but retains calls.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import {createBacking} from '../playground/host.mjs';
const [compilerPath]=process.argv.slice(2);
if(!compilerPath)throw Error('usage: node tools/test_native_flavor.mjs COMPILER.wasm');
const compiler=await WebAssembly.compile(await fs.readFile(compilerPath));
const root=`
resource Input;
#[noncopy] enum Open{Ok(Input),Err(u64)}
#[host(input_open)] extern fn open()->Open;
#[host(input_len)] #[flavor(stable_read,s,trusted_abi)] #[flavor_cost(core_memoryless,8,1)]
extern fn size(s:&Input)->u64;
#[host(input_byte)] #[flavor(stable_read_keyed,s,index,trusted_abi)] extern fn byte(s:&Input,index:u64)->u64;
#[host(input_close)] extern fn close(s:Input);
#[flavor(stable_read,s,verified)] #[flavor_cost(default,9,1)] #[flavor_cost(core_memoryless,0,1)]
fn length(s:&Input)->u64{return size(&s);}
#[flavor(stable_read_keyed,s,k,verified)]
fn read(s:&Input,k:u64)->u64{return byte(&s,k);}
fn main()->u64{match open(){Open::Ok(s)=>{let n:u64=length(&s);let b:u64=read(&s,0);close(s);return n+b;},Open::Err(e)=>{return e;},}}
`;
function compile(source,target=''){
 const frame=Buffer.from(target+'\n'+Buffer.byteLength(source)+'\n'+source+'\n@\n');
 const host=createBacking(new Uint8Array(frame));
 const instance=new WebAssembly.Instance(compiler,host.imports);
 const status=instance.exports._start();
 const {wasm,diagnostics}=host.finish();
 return {status,wasm,diagnostics};
}
function run(wasm,bytes){
 const host=createBacking(Uint8Array.from(bytes));
 const instance=new WebAssembly.Instance(new WebAssembly.Module(wasm),host.imports);
 const result=instance.exports._start();host.finish();return result;
}
function accepted(name,src=root,target=''){
 const result=compile(src,target);
 assert.equal(result.status,0n,name);
 assert(result.wasm&&WebAssembly.validate(result.wasm),name);
 assert.equal(run(result.wasm,[40,0]),42n,name);
 assert.throws(()=>run(result.wasm,[]),name+' bounds trap');
 return result;
}
const release=accepted('trusted and verified keyed/length');
accepted('trusted and verified keyed/length Debug',root,'@core-debug');
accepted('maximum decimal costs',root.replace('core_memoryless,8,1','core_memoryless,18446744073709551615,18446744073709551615'));
accepted('default and core distinct cost',root.replace('core_memoryless,0,1','core_memoryless,10,1'));
accepted('tail forwarding',root.replace('return byte(&s,k);','byte(&s,k)'));
accepted('forwarding chain',root.replace('fn main()', '#[flavor(stable_read,s,verified)] fn length2(s:&Input)->u64{return length(&s);} fn main()').replace('n:u64=length(&s)','n:u64=length2(&s)'));
accepted('forwarding grouping',root.replace('return size(&s);','return (size(&s));'));
let rejected=0;
for(const [name,src,target] of [
 ['cost only',root.replace('#[flavor(stable_read,s,trusted_abi)]','')],
 ['duplicate cost',root.replace('#[flavor_cost(core_memoryless,8,1)]','#[flavor_cost(core_memoryless,8,1)] #[flavor_cost(core_memoryless,10,1)]')],
 ['duplicate contract',root.replace('#[flavor(stable_read,s,trusted_abi)]','#[flavor(stable_read,s,trusted_abi)] #[flavor(stable_read,s,trusted_abi)]')],
 ['unknown target',root.replace('core_memoryless,8,1','invalid_target,8,1')],
 ['decimal overflow',root.replace('core_memoryless,8,1','core_memoryless,18446744073709551616,1')],
 ['hex cost',root.replace('core_memoryless,8,1','core_memoryless,0x8,1')],
 ['wrong owner',root.replace('stable_read,s,trusted_abi','stable_read,wrong,trusted_abi')],
 ['wrong key',root.replace('stable_read_keyed,s,index,trusted_abi','stable_read_keyed,s,unknown,trusted_abi')],
 ['wrong ABI mode',root.replace('stable_read,s,trusted_abi','stable_read,s,verified')],
 ['wrong host primitive',root.replace('stable_read_keyed,s,index,trusted_abi','stable_read,s,trusted_abi')],
 ['wrapper trust spoof',root.replace('stable_read,s,verified','stable_read,s,trusted_abi')],
 ['unproved wrapper',root.replace('return size(&s);','return size(&s)+1;')],
 ['wrong forwarded key',root.replace('return byte(&s,k);','return byte(&s,0);')],
 ['forwarding cycle',root.replace('return size(&s);','return length(&s);')],
 ['unproved base',root.replace('#[flavor(stable_read_keyed,s,index,trusted_abi)]','')],
 ['mutable host',root.replace('size(s:&Input)','size(s:&mut Input)')],
 ['Flavor statement',root.replace('let n:u64=length(&s);','#[flavor(stable_read,s,verified)] let n:u64=length(&s);')],
 ['unused generic',root+'\n#[flavor(stable_read,s,verified)] fn unused<T>(s:&Input,x:T)->u64{return size(&s);}'],
 ['generic body statement',root+'\nfn unused<T>(s:&Input,x:T)->u64{#[flavor(stable_read,s,verified)] let n:u64=size(&s);return n;}'],
 ['unused generic struct',root+'\n#[copy] #[flavor(stable_read,s,verified)] struct Unused<T>{value:T}'],
 ['unsupported WASI',root,'@wasi-p1'],
]){
 const result=compile(src,target);
 assert.notEqual(result.status,0n,name);
 assert(!result.wasm,name+' must not publish artifact');
 rejected++;
}
console.log(JSON.stringify({accepted:7,rejected,releaseBytes:release.wasm.length,contractBoundary:'native validation, not read-call elimination'}));

const storage=`
resource Provider; resource Block;
#[noncopy] enum ProviderResult{Ok(Provider),Err(u64)}
#[noncopy] enum BlockResult{Ok(Block),Err(u64)}
#[noncopy] enum Closing{Closed,Busy(Provider)}
enum Word{Ok(u64),Err(u64)}
enum Status{Ok,Err(u64)}
#[host(provider_open)] extern fn open()->ProviderResult;
#[host(block_alloc)] extern fn allocate(p:&Provider,capacity:u64)->BlockResult;
#[host(block_len)] #[flavor(stable_read,b,trusted_abi)] extern fn length(b:&Block)->u64;
#[host(block_get)] #[flavor(stable_read_keyed,b,index,trusted_abi)] #[flavor_cost(core_memoryless,12,1)] extern fn fetch(b:&Block,index:u64)->Word;
#[host(block_push)] extern fn push(b:&mut Block,v:u64)->Status;
#[host(block_set)] extern fn set(b:&mut Block,k:u64,v:u64)->Status;
#[host(block_close)] extern fn close(b:Block);
#[host(provider_close)] extern fn finish(p:Provider)->Closing;
#[flavor(stable_read_keyed,b,k,verified)] fn read(b:&Block,k:u64)->Word{return fetch(&b,k);}
fn value(b:&Block,k:u64)->u64{match read(&b,k){Word::Ok(n)=>{return n;},Word::Err(e)=>{return e;},}}
fn work(p:&Provider)->u64{match allocate(&p,1){BlockResult::Ok(b)=>{let mut x:Block=b;match push(&mut x,7){Status::Ok=>{},Status::Err(e)=>{close(x);return e;},}let n:u64=value(&x,0)+value(&x,3)+length(&x);close(x);return n;},BlockResult::Err(e)=>{return e;},}}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn main()->u64{match open(){ProviderResult::Ok(p)=>{let n:u64=work(&p);return n+settle(p);},ProviderResult::Err(e)=>{return e;},}}
`;
const validStorage=compile(storage);assert.equal(validStorage.status,0n,'Block contracts');
assert(validStorage.wasm&&WebAssembly.validate(validStorage.wasm));
assert.equal(run(validStorage.wasm,[]),9n,'exact Block Ok/Err and length semantics');
const debugStorage=compile(storage,'@core-debug');assert.equal(debugStorage.status,0n,'Block Debug');assert(debugStorage.wasm&&WebAssembly.validate(debugStorage.wasm));assert.equal(run(debugStorage.wasm,[]),9n);
for(const src of [
 storage.replace('stable_read_keyed,b,index,trusted_abi','stable_read,b,trusted_abi'),
 storage.replace('stable_read_keyed,b,k,verified','stable_read_keyed,b,k,trusted_abi'),
 storage.replace('return fetch(&b,k);','return fetch(&b,k+1);'),
]){
 const r=compile(src);assert.notEqual(r.status,0n);assert(!r.wasm);
}
console.log('Block stable/keyed valid and exact runtime 9; 3 invalid contracts rejected');

// Optional separately compiled native signature-table probe: semantic
// certificates must remain present even with missing or unfavorable costs.
if(process.argv[3]){
 const probe=await fs.readFile(process.argv[3]);
 const bits=src=>run(probe,Buffer.from('\n'+Buffer.byteLength(src)+'\n'+src+'\n@\n'));
 assert.equal(bits(root),31n,'all four relations, only host length profitable');
 assert.equal(bits(root.replace('core_memoryless,0,1','core_memoryless,10,1')),95n,'core override profitable');
 assert.equal(bits(root.replace('#[flavor_cost(core_memoryless,0,1)]','')),95n,'default fallback profitable');
 assert.equal(bits(root.replace('core_memoryless,8,1','core_memoryless,18446744073709551615,18446744073709551615')),15n,'overflow-safe cost comparison, same semantic certs');
 assert.equal(bits(root.replace('#[flavor_cost(core_memoryless,8,1)]','#[flavor_cost(wasi_p1,10,1)]')),15n,'nonselected target does not affect certificate');
 console.log('native relation vs target profitability probe: 5 cases passed');
}

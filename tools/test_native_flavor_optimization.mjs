// Actual native compiler effect-reuse regression: physical Wasm calls and
// actual runtime host calls are independent evidence.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import {spawnSync} from 'node:child_process';
import {createBacking} from '../playground/host.mjs';
const [compilerPath]=process.argv.slice(2);
if(!compilerPath)throw Error('usage: node tools/test_native_flavor_optimization.mjs COMPILER.wasm');
const compiler=await WebAssembly.compile(await fs.readFile(compilerPath));
const prelude=`
resource Input;
#[noncopy] enum Open{Ok(Input),Err(u64)}
#[host(input_open)] extern fn open()->Open;
#[host(input_len)] #[flavor(stable_read,s,trusted_abi)] #[flavor_cost(core_memoryless,8,1)] extern fn size(s:&Input)->u64;
#[host(input_byte)] #[flavor(stable_read_keyed,s,k,trusted_abi)] #[flavor_cost(core_memoryless,12,1)] extern fn byte(s:&Input,k:u64)->u64;
#[host(input_close)] extern fn close(s:Input);
#[flavor(stable_read,s,verified)] #[flavor_cost(core_memoryless,8,1)] fn length(s:&Input)->u64{return size(&s);}
`;
const main=body=>prelude+'fn main()->u64{match open(){Open::Ok(s)=>{'+body+'},Open::Err(e)=>{return e;},}}';
function compile(src,marker=''){
 const backing=createBacking(Uint8Array.from(Buffer.from(marker+'\n'+Buffer.byteLength(src)+'\n'+src+'\n@\n')));
 const i=new WebAssembly.Instance(compiler,backing.imports);
 const status=i.exports._start();const {wasm}=backing.finish();
 assert.equal(status,0n);assert(wasm&&WebAssembly.validate(wasm));return wasm;
}
function execute(wasm,bytes){
 const backing=createBacking(Uint8Array.from(bytes));const counts={};
 const imports=Object.fromEntries(Object.entries(backing.imports).map(([abi,funcs])=>[abi,Object.fromEntries(Object.entries(funcs).map(([name,fn])=>[name,(...args)=>{
   counts[name]=(counts[name]||0)+1;return fn(...args);
 }]))]));
 const i=new WebAssembly.Instance(new WebAssembly.Module(wasm),imports);
 try{const result=i.exports._start();backing.finish();return{result,counts};}
 catch(error){return{error,counts};}
}
function staticCalls(wasm){
 const p=spawnSync('wasm-tools',['print','-'],{input:Buffer.from(wasm),encoding:'utf8'});
 assert.equal(p.status,0,p.stderr);
 return [...p.stdout.matchAll(/^\s*call\s+\d+\s*$/gm)].length;
}
for(const [name,body,host,expected] of [
 ['stable','let a:u64=size(&s);let b:u64=size(&s);close(s);return a+b;','input_len',4n],
 ['wrapper','let a:u64=length(&s);let b:u64=length(&s);close(s);return a+b;','input_len',4n],
 ['keyed literal','let a:u64=byte(&s,0);let b:u64=byte(&s,0);close(s);return a+b;','input_byte',6n],
 ['keyed local','let mut k:u64=0;let a:u64=byte(&s,k);let b:u64=byte(&s,k);close(s);return a+b;','input_byte',6n],
]){
 const src=main(body);
 const baseline=compile(src.replaceAll('core_memoryless,8,1','core_memoryless,0,1').replaceAll('core_memoryless,12,1','core_memoryless,0,1'));
 const optimized=compile(src),debug=compile(src,'@core-debug');
 const before=execute(baseline,[3,7]),after=execute(optimized,[3,7]),observed=execute(debug,[3,7]);
 assert.equal(observed.result,expected,name+' Debug result');assert.equal(observed.counts[host],2,name+' Debug retains both actual host calls');
 assert.equal(staticCalls(debug),staticCalls(baseline),name+' Debug retains physical calls');
 assert.equal(before.result,expected,name);assert.equal(after.result,expected,name);
 assert.equal(before.counts[host],2,name+' baseline physical host behavior');
 assert.equal(after.counts[host],1,name+' optimized actual host call count');
 assert.equal(staticCalls(optimized),staticCalls(baseline)-1,name+' actual emitted Wasm call removal');
 if(host==='input_byte'){
   const trap=execute(optimized,[]);assert(trap.error,name+' retains first bounds failure');assert.equal(trap.counts[host],1);
 }
 console.log(name+': Release physical call -1, host 2 -> 1; Debug physical/runtime calls retained 2');
}
for(const [name,body,expected] of [
 ['different key','let a:u64=byte(&s,0);let b:u64=byte(&s,1);close(s);return a+b;',10n],
 ['key mutation','let mut k:u64=0;let a:u64=byte(&s,k);k=1;let b:u64=byte(&s,k);close(s);return a+b;',10n],
 ['intervening effect','let a:u64=byte(&s,0);let n:u64=size(&s);let b:u64=byte(&s,0);close(s);return a+b+n;',8n],
]){
 const wasm=compile(main(body));const r=execute(wasm,[3,7]);assert.equal(r.result,expected,name);assert.equal(r.counts.input_byte,2,name);
 console.log(name+': original calls preserved');
}

const storage=`
resource Provider; resource Block;
#[noncopy] enum ProviderResult{Ok(Provider),Err(u64)}
#[noncopy] enum BlockResult{Ok(Block),Err(u64)}
#[noncopy] enum Closing{Closed,Busy(Provider)}
enum Word{Ok(u64),Err(u64)}
enum Status{Ok,Err(u64)}
#[host(provider_open)] extern fn open()->ProviderResult;
#[host(block_alloc)] extern fn allocate(p:&Provider,capacity:u64)->BlockResult;
#[host(block_len)] extern fn length(b:&Block)->u64;
#[host(block_get)] #[flavor(stable_read_keyed,b,index,trusted_abi)] #[flavor_cost(core_memoryless,12,1)] extern fn fetch(b:&Block,index:u64)->Word;
#[host(block_push)] extern fn push(b:&mut Block,v:u64)->Status;
#[host(block_set)] extern fn set(b:&mut Block,k:u64,v:u64)->Status;
#[host(block_close)] extern fn close(b:Block);
#[host(provider_close)] extern fn finish(p:Provider)->Closing;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn main()->u64{match open(){ProviderResult::Ok(p)=>{let n:u64=work(&p);return n+settle(p);},ProviderResult::Err(e)=>{return e;},}}
fn sum(a:Word,c:Word)->u64{
 match a{Word::Ok(v)=>{match c{Word::Ok(w)=>{return v*100+w;},Word::Err(e)=>{return 999;},}},Word::Err(e)=>{match c{Word::Err(f)=>{return e+f;},Word::Ok(w)=>{return 999;},}},}
}
`;
const block=storage+`
fn read(b:&Block,k:u64)->u64{let a:Word=fetch(&b,k);let c:Word=fetch(&b,k);return sum(a,c);}
fn work(p:&Provider)->u64{match allocate(&p,1){BlockResult::Ok(b)=>{let mut x:Block=b;
 match push(&mut x,7){Status::Ok=>{},Status::Err(e)=>{close(x);return e;},}
 let n:u64=read(&x,0);let e:u64=read(&x,3);close(x);return n+e;
},BlockResult::Err(e)=>{return e;},}}
`;
const baseBlock=compile(block.replace('core_memoryless,12,1','core_memoryless,0,1'));
const optimizedBlock=compile(block);
let a=execute(baseBlock,[]),b=execute(optimizedBlock,[]);
const debugBlock=compile(block,'@core-debug'),debugResult=execute(debugBlock,[]);assert.equal(debugResult.result,709n);assert.equal(debugResult.counts.block_get,4);assert.equal(staticCalls(debugBlock),staticCalls(baseBlock));
assert.equal(a.result,709n);assert.equal(b.result,709n,'Copy enum exact Ok/Error tag and payload');
assert.equal(a.counts.block_get,4);assert.equal(b.counts.block_get,2);
assert.equal(staticCalls(optimizedBlock),staticCalls(baseBlock)-1);
console.log('Block Copy enum: Release physical call -1, host 4 -> 2; Debug retains 4, exact Ok/Error');
const mut=storage+`
fn read(b:&mut Block)->u64{let a:Word=fetch(&b,0);match set(&mut b,0,9){Status::Ok=>{},Status::Err(e)=>{return e;},}let c:Word=fetch(&b,0);return sum(a,c);}
fn work(p:&Provider)->u64{match allocate(&p,1){BlockResult::Ok(b)=>{let mut x:Block=b;match push(&mut x,7){Status::Ok=>{},Status::Err(e)=>{close(x);return e;},}let n:u64=read(&mut x);close(x);return n;},BlockResult::Err(e)=>{return e;},}}
`;
let r=execute(compile(mut),[]);assert.equal(r.result,709n);assert.equal(r.counts.block_get,2);
const distinct=storage+`
fn read(a:&Block,b:&Block)->u64{let x:Word=fetch(&a,0);let y:Word=fetch(&b,0);return sum(x,y);}
fn second(p:&Provider,a:&Block)->u64{match allocate(&p,1){BlockResult::Ok(b)=>{let mut y:Block=b;match push(&mut y,9){Status::Ok=>{},Status::Err(e)=>{close(y);return e;},}let n:u64=read(&a,&y);close(y);return n;},BlockResult::Err(e)=>{return e;},}}
fn work(p:&Provider)->u64{match allocate(&p,1){BlockResult::Ok(b)=>{let mut x:Block=b;match push(&mut x,7){Status::Ok=>{},Status::Err(e)=>{close(x);return e;},}let n:u64=second(&p,&x);close(x);return n;},BlockResult::Err(e)=>{return e;},}}
`;
r=execute(compile(distinct),[]);assert.equal(r.result,709n);assert.equal(r.counts.block_get,2);
console.log('Block mutation and distinct resource lanes retain original calls');
const branch=main('let mut v:u64=0;if byte(&s,0)==0{let a:u64=size(&s);v=a;}let b:u64=size(&s);close(s);return v+b;');
for(const [bytes,expected,count] of [[[0,1],4n,2],[[1,0],2n,1]]){
 r=execute(compile(branch),bytes);assert.equal(r.result,expected);assert.equal(r.counts.input_len,count);
}
console.log('Branch with skipped observation retains necessary first/second calls');
const triple=main('let a:u64=size(&s);let b:u64=size(&s);let c:u64=size(&s);close(s);return a+b+c;');
const tripleBase=compile(triple.replaceAll('core_memoryless,8,1','core_memoryless,0,1'));
const tripleOptimized=compile(triple);
r=execute(tripleOptimized,[3,7]);assert.equal(r.result,6n);assert.equal(r.counts.input_len,1,'reuse original successful read for full chain');
assert.equal(staticCalls(tripleOptimized),staticCalls(tripleBase)-2);
console.log('Three consecutive immutable lets: physical call -2, host 3 -> 1');
for(const body of [
 'let mut a:u64=size(&s);let b:u64=size(&s);close(s);return a+b;',
 'let a:u64=length(&s);let b:u64=size(&s);close(s);return a+b;',
]){
 r=execute(compile(main(body)),[3,7]);assert.equal(r.result,4n);assert.equal(r.counts.input_len,2);
}
console.log('Mutable result and distinct callable boundaries conservatively retain original calls');

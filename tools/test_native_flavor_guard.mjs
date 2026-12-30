// Actual native Wasm regression for common guarded Flavor prefix. This
// derives a state-machine continuation fact from the first noncontinuing
// true arm, not a speculative read or hidden dynamic initialized flag.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import {spawnSync} from 'node:child_process';
import {createBacking} from '../playground/host.mjs';
const [path]=process.argv.slice(2);
if(!path)throw Error('usage: node tools/test_native_flavor_guard.mjs COMPILER.wasm');
const compiler=await WebAssembly.compile(await fs.readFile(path));
const prelude=`
resource Input;
#[noncopy] enum Open{Ok(Input),Err(u64)}
#[host(input_open)] extern fn open()->Open;
#[host(input_len)] extern fn size(s:&Input)->u64;
#[host(input_byte)] #[flavor(stable_read_keyed,s,k,trusted_abi)] #[flavor_cost(core_memoryless,12,1)] extern fn byte(s:&Input,k:u64)->u64;
#[host(input_close)] extern fn close(s:Input);
fn run(s:&Input)->u64{
 let len:u64=size(&s);let mut at:u64=0;let mut count:u64=0;
 while at<len{
 CONDS
 at=at+1;count=count+1;
 }
 return count;
}
fn main()->u64{match open(){Open::Ok(s)=>{let n:u64=run(&s);close(s);return n;},Open::Err(e)=>{return e;},}}
`;
const guards=`
 if at+1<len && byte(&s,at)==47 && byte(&s,at+1)==47 {at=at+2;continue;}
 if at+1<len && byte(&s,at)==47 && byte(&s,at+1)==42 {at=at+2;continue;}
`;
function compile(source){
 const host=createBacking(Uint8Array.from(Buffer.from('\n'+Buffer.byteLength(source)+'\n'+source+'\n@\n')));
 const i=new WebAssembly.Instance(compiler,host.imports);
 const status=i.exports._start();const {wasm}=host.finish();assert.equal(status,0n);
 assert(wasm&&WebAssembly.validate(wasm));return wasm;
}
const source=body=>prelude.replace('CONDS',body);
function execute(wasm,bytes){
 const host=createBacking(Uint8Array.from(bytes));let calls=0;
 const imports=Object.fromEntries(Object.entries(host.imports).map(([abi,funcs])=>[abi,Object.fromEntries(Object.entries(funcs).map(([name,fn])=>[name,(...args)=>{if(name==='input_byte')calls++;return fn(...args); }]))]));
 const i=new WebAssembly.Instance(new WebAssembly.Module(wasm),imports);
 try{const result=i.exports._start();host.finish();return {result,calls};}catch(error){return {error,calls};}
}
function staticCalls(wasm){
 const p=spawnSync('wasm-tools',['print','-'],{input:Buffer.from(wasm),encoding:'utf8'});assert.equal(p.status,0,p.stderr);
 return [...p.stdout.matchAll(/^\s*call\s+\d+\s*$/gm)].length;
}
const original=compile(source(guards).replace('core_memoryless,12,1','core_memoryless,0,1'));
const optimized=compile(source(guards));
for(const [bytes,expected,before,after] of [
 [[1,2,3],3n,4,2],
 [[47,47,1],1n,2,2],
 [[47,42,1],1n,4,3],
 [[47,1,2],3n,6,4],
 [[],0n,0,0],
 [[1],1n,0,0],
]){
 const a=execute(original,bytes),b=execute(optimized,bytes);
 assert.equal(a.result,expected);assert.equal(b.result,expected);
 assert.equal(a.calls,before,'baseline exact host calls');assert.equal(b.calls,after,'cached guarded prefix actual calls');
}
assert.equal(staticCalls(optimized),staticCalls(original)-1,'second guarded prefix physical call absent');
console.log('Real lexer-style repeated guarded prefix: physical call -1; all six path/short-circuit cases exact');
for(const [name,cond,bytes] of [
 ['first true arm can fall through and mutate key',guards.replace('at=at+2;continue;','at=at+1;'),[47,47,1,2]],
 ['different guard',guards.replace(/if at\+1<len/g,(v,...args)=>args[0]===2?v:'if at+2<len'),[1,2,3,4]],
 ['different read key',guards.replace('byte(&s,at)==47 && byte(&s,at+1)==42','byte(&s,at+1)==47 && byte(&s,at+1)==42'),[1,47,42,2]],
 ['unknown effect',guards.replace('byte(&s,at+1)==47','size(&s)==47'),[1,2,3,4]],
]){
 const src=source(cond),a=compile(src.replace('core_memoryless,12,1','core_memoryless,0,1')),b=compile(src);
 const baseline=execute(a,bytes),actual=execute(b,bytes);
 assert.equal(actual.result,baseline.result,name);assert.equal(actual.calls,baseline.calls,name+' must not reduce');
 assert.equal(staticCalls(a),staticCalls(b),name+' must retain physical calls');
}
console.log('Guard negative cases preserved');
const trapSource=source('let key:u64=at+1;'+guards.replaceAll('at+1<len && byte(&s,at)==47','at<len && byte(&s,key)==47'));
const trapBase=compile(trapSource.replace('core_memoryless,12,1','core_memoryless,0,1'));
const trapOptimized=compile(trapSource);
const trapA=execute(trapBase,[47]),trapB=execute(trapOptimized,[47]);
assert(trapA.error&&trapB.error,'both preserve first taken bounds trap');
assert.equal(trapA.calls,1);assert.equal(trapB.calls,1);
assert.equal(staticCalls(trapOptimized),staticCalls(trapBase)-1,'still eliminates later unreachable-on-error read in successful paths');
console.log('First taken guarded read bounds trap preserved exactly');
// Exhaustive tiny lexer-oriented alphabet; actual native output must agree
// for every branch combination, including skipped first/second reads.
let checked=0;
const alphabet=[0,42,47,255];
function differential(bytes,remaining){
 const a=execute(original,bytes),b=execute(optimized,bytes);
 assert.equal(!!b.error,!!a.error,'same trap status '+bytes);
 assert.equal(b.result,a.result,'same output '+bytes);
 assert(b.calls<=a.calls,'never introduce a speculative read '+bytes);
 checked++;
 if(remaining>0)for(const n of alphabet)differential([...bytes,n],remaining-1);
}
differential([],4);
assert.equal(checked,341);
console.log('341 exhaustive actual runtime branch/input combinations agree');

const elseSource=source(guards.replace('at=at+2;continue;}','at=at+2;continue;} else {at=at+1;}'));
const elseBase=compile(elseSource.replace('core_memoryless,12,1','core_memoryless,0,1'));
const elseOpt=compile(elseSource);
let ea=execute(elseBase,[1,2,3,4]),eb=execute(elseOpt,[1,2,3,4]);
assert.equal(ea.result,eb.result);assert.equal(ea.calls,eb.calls);assert.equal(staticCalls(elseBase),staticCalls(elseOpt));
const nestedScratchSource=source(guards.replaceAll('at+1<len && byte(&s,at)==47','at<len && byte(&s,at+1)==47'));
const nestedBase=compile(nestedScratchSource.replace('core_memoryless,12,1','core_memoryless,0,1'));
const nestedOpt=compile(nestedScratchSource);
assert.equal(staticCalls(nestedBase),staticCalls(nestedOpt),'unsupported nested scratch initialization remains conservative');
console.log('Else mutation and unsupported nested scratch proof retain calls');

const storage=`
resource Provider; resource Block;
#[noncopy] enum ProviderResult{Ok(Provider),Err(u64)}
#[noncopy] enum BlockResult{Ok(Block),Err(u64)}
#[noncopy] enum Closing{Closed,Busy(Provider)}
enum Word{Ok(u64),Err(u64)}
enum Status{Ok,Err(u64)}
#[host(provider_open)] extern fn open()->ProviderResult;
#[host(block_alloc)] extern fn allocate(p:&Provider,capacity:u64)->BlockResult;
#[host(block_len)] #[flavor(stable_read,b,trusted_abi)] #[flavor_cost(core_memoryless,8,1)] extern fn length(b:&Block)->u64;
#[host(block_get)] extern fn fetch(b:&Block,index:u64)->Word;
#[host(block_push)] extern fn push(b:&mut Block,v:u64)->Status;
#[host(block_set)] extern fn set(b:&mut Block,k:u64,v:u64)->Status;
#[host(block_close)] extern fn close(b:Block);
#[host(provider_close)] extern fn finish(p:Provider)->Closing;
fn read(a:&Block,b:&Block,c:bool)->u64{if c&&length(&a)==1&&false{return 99;}if c&&length(&b)==1&&true{return 2;}return 3;}
fn second(p:&Provider,a:&Block)->u64{match allocate(&p,1){BlockResult::Ok(b)=>{let y:Block=b;let n:u64=read(&a,&y,true);close(y);return n;},BlockResult::Err(e)=>{return e;},}}
fn work(p:&Provider)->u64{match allocate(&p,1){BlockResult::Ok(b)=>{let mut x:Block=b;match push(&mut x,7){Status::Ok=>{},Status::Err(e)=>{close(x);return e;},}let n:u64=second(&p,&x);close(x);return n;},BlockResult::Err(e)=>{return e;},}}
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn main()->u64{match open(){ProviderResult::Ok(p)=>{let n:u64=work(&p);return n+settle(p);},ProviderResult::Err(e)=>{return e;},}}
`;
const storageBase=compile(storage.replace('core_memoryless,8,1','core_memoryless,0,1')),storageOpt=compile(storage);
assert.equal(execute(storageBase,[]).result,3n);assert.equal(execute(storageOpt,[]).result,3n);
assert.equal(staticCalls(storageBase),staticCalls(storageOpt),'distinct resource owner prefixes must not merge');
console.log('Distinct Block resource owner cannot match the guard');

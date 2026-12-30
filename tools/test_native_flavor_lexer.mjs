// Compile the actual repository lexer with the native compiler twice,
// cost-disabled and actual production Flavor stdlib. Real source inputs must
// produce exactly equal lexer digests and fewer actual byte host calls.
import fs from 'node:fs/promises';
import assert from 'node:assert/strict';
import {createBacking} from '../playground/host.mjs';
const [compilerPath]=process.argv.slice(2);
if(!compilerPath)throw Error('usage: node tools/test_native_flavor_lexer.mjs COMPILER.wasm');
const repo=new URL('../',import.meta.url);
const read=path=>fs.readFile(new URL(path,repo));
const compiler=await WebAssembly.compile(await fs.readFile(compilerPath));
const frame=(name,src)=>Buffer.concat([Buffer.from(name+'\n'+src.length+'\n'),src,Buffer.from('\n@\n')]);
const entry=await read('examples/codes/bootstrap-lexer-file.nk');
const modules=await Promise.all(['lexer','lexer_input','unicode'].map(async n=>frame('bootstrap::'+n,await read('bootstrap/'+n+'.nk'))));
const lib=await read('library/std/io/input.nk');
function replaceOne(text,old,replacement){
 assert.equal(text.split(old).length,2,'exactly one known stdlib declaration');
 return text.replace(old,replacement);
}
// Keep production declarations in both artifacts: the baseline only
// disables the two Core cost choices.
let text=lib.toString();
text=replaceOne(text,'#[flavor_cost(core_memoryless,8,1)]','#[flavor_cost(core_memoryless,0,1)]');
text=replaceOne(text,'#[flavor_cost(core_memoryless,12,1)]','#[flavor_cost(core_memoryless,0,1)]');
const costDisabled=Buffer.from(text);
function compile(bytes){
 const bundle=Buffer.concat([frame('',entry),...modules,frame('std::io::input',bytes)]);
 const host=createBacking(Uint8Array.from(bundle));
 const i=new WebAssembly.Instance(compiler,host.imports),status=i.exports._start(),r=host.finish();
 assert.equal(status,0n,'actual native lexer bundle');
 assert(r.wasm&&WebAssembly.validate(r.wasm));
 return new WebAssembly.Module(r.wasm);
}
const baseline=compile(costDisabled),optimized=compile(lib);
function run(module,bytes){
 const host=createBacking(Uint8Array.from(bytes));let calls=0;
 const imports=Object.fromEntries(Object.entries(host.imports).map(([abi,f])=>[abi,Object.fromEntries(Object.entries(f).map(([name,fn])=>[name,(...args)=>{if(name==='input_byte')calls++;return fn(...args);}]))]));
 const i=new WebAssembly.Instance(module,imports),digest=i.exports._start();host.finish();
 return {digest,calls};
}
for(const name of ['examples/codes/sieve-of-eratosthenes.nk','bootstrap/lexer_input.nk','bootstrap/parser.nk']){
 const bytes=await read(name),a=run(baseline,bytes),b=run(optimized,bytes);
 assert.equal(a.digest,b.digest,name+' exact digest');
 assert(b.calls<a.calls,name+' actual hot host calls must decrease');
 console.log(JSON.stringify({source:name,digest:a.digest.toString(),baseline:a.calls,optimized:b.calls,saved:a.calls-b.calls}));
}

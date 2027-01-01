// Actual Native compiler only: no Rust fallback or Wasm rewriting.
import fs from 'node:fs/promises';
import assert from 'node:assert/strict';
import {createBacking} from '../playground/host.mjs';
import {createRuntimeDiagnosticMap,executeWebReported,NatkRuntimeError} from '../playground/runtime-diagnostics.mjs';
const [path]=process.argv.slice(2);
if(!path)throw Error('usage: node tools/test_native_web_runtime_diagnostics.mjs COMPILER.wasm');
const compiler=await WebAssembly.compile(await fs.readFile(path));
const frame=(marker,src,modules=[])=>{
  let offset=0;
  const entries=[],pieces=[];
  for(const [name,source] of [[marker,src],...modules]){
    const b=Buffer.from(source);
    const header=Buffer.from(name+'\n'+b.length+'\n');
    const start=offset+header.length,end=start+b.length;
    entries.push({path:entries.length?name:'<entry>',source,start,end});
    pieces.push(header,b,Buffer.from('\n@\n'));offset=end+3;
  }
  return {bytes:Buffer.concat(pieces),entries};
};
function compile(marker,src,modules=[],authorize=false){
  const bundle=frame(marker,src,modules);
  const backing=createBacking(bundle.bytes,authorize?{runtimeReporting:'stack'}:{});
  const instance=new WebAssembly.Instance(compiler,backing.imports);
  const status=BigInt.asUintN(64,instance.exports._start());
  return {code:Number(status&1023n),bundle,...backing.finish()};
}
async function mapOf(result){
  assert.equal(result.code,0);
  assert.equal(result.runtimeReporting,'stack','explicit native report handshake');
  const sites=result.runtimeSites.map(r=>{
    const source=result.bundle.entries.findIndex(e=>r.start>=e.start&&r.end<=e.end);
    assert(source>=0,'site source belongs to one frame');
    const {start}=result.bundle.entries[source];
    return [r.id,r.functionIndex,r.offset,r.reason,source,r.start-start,r.end-start];
  });
  return createRuntimeDiagnosticMap(result.wasm,{mode:'stack',sources:result.bundle.entries.map(e=>[e.path,e.source]),sites});
}
const overflow='fn add(a:u64,b:u64)->u64{a+b}fn main()->u64{add(18446744073709551615,1)}';
const bounds='fn at(s:str16,i:u64)->u64{s[i]}fn main()->u64{at("竹",3)}';
const cases=[
  ['overflow',overflow,[],1,'a+b','<entry>'],
  ['bounds',bounds,[],2,'s[i]','<entry>'],
  ['linked','use math::add;fn main()->u64{return add(18446744073709551615,1);}',[['math','pub fn add(a:u64,b:u64)->u64{return a+b;}']],1,'a+b','math'],
  ['safe','fn main()->u64{return 42;}',[],0,'','<entry>'],
  ['satisfied-hard-proof','#[require(overflow_check)]fn main()->u64{return 42;}',[],0,'','<entry>'],
  ['warning','#[expect(computation)]'+overflow,[],1,'a+b','<entry>'],
];
for(const [core,web] of [['@core-release','@web-stack'],['@core-debug','@web-stack-dbg']]){
  for(const [name,source,modules,reason,expr,sourcePath] of cases){
    const ordinary=compile(core,source,modules);
    assert.equal(ordinary.code,0,name+' ordinary');
    const actual=compile(web,source,modules,true);
    assert.equal(actual.code,0,name+' Web');
    assert.deepEqual(actual.wasm,ordinary.wasm,name+' stack bytes identical');
    const normalized=r=>r.diagnostics.map(d=>({...d,start:d.start-r.bundle.entries[0].start,end:d.end-r.bundle.entries[0].start}));
    assert.deepEqual(normalized(actual),normalized(ordinary),name+' warning semantics unchanged');
    if(name==='warning')assert.equal(actual.diagnostics.length,1,'actual warning survives alongside site');
    const map=await mapOf(actual);
    assert.equal(map.sites.length,reason?1:0,name+' live site coverage');
    if(reason){
      const row=map.sites[0],e=actual.bundle.entries[row[4]];
      assert.equal(row[3],reason);assert.equal(e.path,sourcePath);
      assert.equal(Buffer.from(e.source).subarray(row[5],row[6]).toString(),expr);
      await assert.rejects(executeWebReported(actual.wasm,map),e=>e instanceof NatkRuntimeError&&e.reason===(reason===1?'overflow':'bounds'));
    }else assert.equal(await executeWebReported(actual.wasm,map),'42');
    console.log(name,web,'bytes='+actual.wasm.length,'sites='+map.sites.length);
  }
}
const dead='fn unused(a:u64,b:u64)->u64{a+b}fn main()->u64{return 42;}';
for(const [core,web,count] of [['@core-release','@web-stack',0],['@core-debug','@web-stack-dbg',1]]){
  const ordinary=compile(core,dead),actual=compile(web,dead,[],true);
  assert.deepEqual(actual.wasm,ordinary.wasm);
  const map=await mapOf(actual);assert.equal(map.sites.length,count,'reachable physical body coverage');
  assert.equal(await executeWebReported(actual.wasm,map),'42');
  console.log('dead body',web,'sites='+count);
}
for(const [core,web] of [['@core-release','@web-stack'],['@core-debug','@web-stack-dbg']]){
  const hard='#[require(overflow_check)]'+overflow;
  const ordinary=compile(core,hard),reported=compile(web,hard,[],true);
  assert.equal(ordinary.code,106,'ordinary retained hard check rejection');
  assert.equal(reported.code,ordinary.code,'Web retained hard check rejection');
  assert.equal(reported.wasm,null);assert.equal(reported.runtimeReporting,null);
}
const invalid=compile('@web-stack','fn main()->u64{return missing;}',[],true);
assert.notEqual(invalid.code,0);assert.equal(invalid.wasm,null);assert.equal(invalid.runtimeReporting,null);
const ioSource=await fs.readFile(new URL('../examples/codes/hello-world.nk',import.meta.url),'utf8');
const ioModules=await Promise.all([
  ['core::result','library/core/result.nk'],
  ['std::io','library/std/io/mod.nk'],
  ['std::io::buffer','library/std/io/buffer.nk'],
  ['std::io::error','library/std/io/error.nk'],
  ['std::io::stdio','library/std/io/stdio.nk'],
  ['std::io::writer','library/std/io/writer.nk'],
].map(async ([name,file])=>[name,await fs.readFile(new URL('../'+file,import.meta.url),'utf8')]));
assert.equal(compile('@core-release',ioSource,ioModules).code,0,'ordinary Core I/O unchanged');
const unsupported=compile('@web-stack',ioSource,ioModules,true);
assert.notEqual(unsupported.code,0,'Web reporting denies unsupported Core I/O');
assert.equal(unsupported.wasm,null);assert.equal(unsupported.runtimeReporting,null);
const unauthorized=compile('@web-stack',overflow);
assert.notEqual(unauthorized.code,0);assert.equal(unauthorized.wasm,null);
console.log('NATIVE_WEB_STACK_GREEN');

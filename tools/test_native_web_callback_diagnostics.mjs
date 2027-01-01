// RED/acceptance fixture for compiler-owned Native callback lowering.
// Actual Native compiler only. The JS receiving host never edits Wasm code.
import fs from 'node:fs/promises';
import assert from 'node:assert/strict';
import {createBacking} from '../playground/host.mjs';
import {executePure} from '../playground/wasm.mjs';
import {createRuntimeDiagnosticMap,executeWebReported,NatkRuntimeError,embedRuntimeDiagnosticMap,validateRuntimeDiagnosticMap} from '../playground/runtime-diagnostics.mjs';
const [path]=process.argv.slice(2);
if(!path)throw Error('usage: node tools/test_native_web_callback_diagnostics.mjs COMPILER.wasm');
const compiler=await WebAssembly.compile(await fs.readFile(path));
const frame=(marker,source)=>{
  const bytes=Buffer.from(source),header=Buffer.from(marker+'\n'+bytes.length+'\n');
  return {bytes:Buffer.concat([header,bytes,Buffer.from('\n@\n')]),start:header.length};
};
function compile(marker,source,authorized=false){
  const bundle=frame(marker,source);
  const host=createBacking(bundle.bytes,authorized?{runtimeReporting:'callback'}:{});
  const instance=new WebAssembly.Instance(compiler,host.imports);
  const status=BigInt.asUintN(64,instance.exports._start());
  return {code:Number(status&1023n),bundle,...host.finish()};
}
async function mapOf(result,source){
  assert.equal(result.code,0);
  assert.equal(result.runtimeReporting,'callback','explicit Native versioned callback report');
  const sites=result.runtimeSites.map(r=>[r.id,r.functionIndex,r.offset,r.reason,0,r.start-result.bundle.start,r.end-result.bundle.start]);
  return createRuntimeDiagnosticMap(result.wasm,{mode:'callback',sources:[['<entry>',source]],sites});
}
const overflow='fn add(a:u64,b:u64)->u64{a+b}fn forward(a:u64,b:u64)->u64{return add(a,b);}fn main()->u64{return forward(18446744073709551615,1);}';
const bounds='fn at(s:str16,i:u64)->u64{s[i]}fn forward(s:str16,i:u64)->u64{return at(s,i);}fn main()->u64{return forward("竹",3);}';
const cases=[
  ['overflow',overflow,1,'a+b'],
  ['bounds',bounds,2,'s[i]'],
];
for(const [core,web] of [['@core-release','@web-callback'],['@core-debug','@web-callback-dbg']]){
  for(const [label,source,reason,expression] of cases){
    const ordinary=compile(core,source);
    assert.equal(ordinary.code,0,label+' ordinary control');
    const result=compile(web,source,true);
    assert.equal(result.code,0,label+' Native Web callback');
    assert(WebAssembly.validate(result.wasm),label+' actual transformed output');
    assert.notDeepEqual(result.wasm,ordinary.wasm,label+' callback is real compiler output');
    const map=await mapOf(result,source);
    assert.equal(map.sites.length,1);
    const row=map.sites[0];
    assert.equal(row[3],reason);
    assert.equal(Buffer.from(source).subarray(row[5],row[6]).toString(),expression);
    const imports=WebAssembly.Module.imports(new WebAssembly.Module(result.wasm));
    assert.deepEqual(imports,[{module:'natk.runtime.diagnostics.v1',name:'panic',kind:'function'}]);
    await assert.rejects(executePure(result.wasm),/denies import/);
    await assert.rejects(executeWebReported(result.wasm,map),e=>e instanceof NatkRuntimeError&&e.siteId===1&&e.reason===(reason===1?'overflow':'bounds'));
    let seen=0;
    const instance=await WebAssembly.instantiate(await WebAssembly.compile(result.wasm),{'natk.runtime.diagnostics.v1':{panic(id){seen=id;}}});
    assert.throws(()=>instance.exports._start(),WebAssembly.RuntimeError,'host returning does not make panic continue');
    assert.equal(seen,1,'exact site ID delivered');
    const embedded=await embedRuntimeDiagnosticMap(result.wasm,map);
    await assert.rejects(executeWebReported(embedded.wasm,undefined),e=>e instanceof NatkRuntimeError&&e.siteId===1);
    const corrupted=JSON.parse(JSON.stringify(map));corrupted.sites[0][2]--;
    await assert.rejects(validateRuntimeDiagnosticMap(result.wasm,corrupted),/site|trap|callback/);
    console.log(label,web,'ordinary='+ordinary.wasm.length,'callback='+result.wasm.length,'site='+row.join(','));
  }
  const noSite='#[require(overflow_check)]fn main()->u64{return 42;}';
  const ordinary=compile(core,noSite),callback=compile(web,noSite,true);
  const noMap=await mapOf(callback,noSite);
  assert.deepEqual(callback.wasm,ordinary.wasm,'zero-site callback has no runtime overhead or import');
  assert.equal(noMap.sites.length,0);
  assert.equal(await executeWebReported(callback.wasm,noMap),'42');
  const hard='#[require(overflow_check)]fn safe()->u64{return 42;}'+overflow.replace('forward(18446744073709551615,1)','forward(18446744073709551615,safe())');
  const blocked=compile(web,hard,true);
  assert.notEqual(blocked.code,0,'required hard scope conflicts must fail closed unless re-proven');
  assert.equal(blocked.wasm,null);assert.equal(blocked.runtimeReporting,null);
}
// Multiple retained cold sites; exact positive IDs are independent of execution order.
const multiple='fn add(a:u64,b:u64)->u64{a+b}fn mul(a:u64,b:u64)->u64{a*b}fn main()->u64{let x=add(1,2);return mul(x,18446744073709551615);}';
const multi=compile('@web-callback',multiple,true),multiMap=await mapOf(multi,multiple);
assert.equal(multiMap.sites.length,2);
assert.deepEqual(multiMap.sites.map(r=>r[0]),[1,2]);
await assert.rejects(executeWebReported(multi.wasm,multiMap),e=>e instanceof NatkRuntimeError&&e.siteId===2&&e.reason==='overflow');
console.log('multiple physical sites, executed ID 2');
// Keep a defined call ordinal >=127 live, exercising shifted canonical LEB.
const chain='fn f0(a:u64,b:u64)->u64{a+b}'+Array.from({length:130},(_,i)=>'fn f'+(i+1)+'(a:u64,b:u64)->u64{return f'+i+'(a,b);}').join('')+'fn main()->u64{return f130(18446744073709551615,1);}';
const wide=compile('@web-callback',chain,true),wideMap=await mapOf(wide,chain);
assert(WebAssembly.validate(wide.wasm));
assert.equal(wideMap.sites.length,1);
await assert.rejects(executeWebReported(wide.wasm,wideMap),e=>e instanceof NatkRuntimeError&&e.siteId===1);
console.log('call ordinal boundary 130 live calls');
const linkedRoot='use math::add;fn main()->u64{return add(18446744073709551615,1);}';
const linkedModule='pub fn add(a:u64,b:u64)->u64{return a+b;}';
const rootFrame=frame('@web-callback',linkedRoot),moduleFrame=frame('math',linkedModule);
const linkedBacking=createBacking(Buffer.concat([rootFrame.bytes,moduleFrame.bytes]),{runtimeReporting:'callback'});
const linkedInstance=new WebAssembly.Instance(compiler,linkedBacking.imports);
assert.equal(linkedInstance.exports._start(),0n);
const linked=linkedBacking.finish(),linkedSites=linked.runtimeSites.map(r=>[r.id,r.functionIndex,r.offset,r.reason,1,r.start-rootFrame.bytes.length-moduleFrame.start,r.end-rootFrame.bytes.length-moduleFrame.start]);
const linkedMap=await createRuntimeDiagnosticMap(linked.wasm,{mode:'callback',sources:[['<entry>',linkedRoot],['math',linkedModule]],sites:linkedSites});
await assert.rejects(executeWebReported(linked.wasm,linkedMap),e=>e instanceof NatkRuntimeError&&e.source==='math'&&Buffer.from(linkedModule).subarray(e.start,e.end).toString()==='a+b');
console.log('linked module callback exact source identity');

const malformed=compile('@web-callback','fn main()->u64{return absent;}',true);
assert.notEqual(malformed.code,0);assert.equal(malformed.wasm,null);assert.equal(malformed.runtimeReporting,null);
const unauthorized=compile('@web-callback',overflow);
assert.notEqual(unauthorized.code,0);assert.equal(unauthorized.wasm,null);
console.log('NATIVE_WEB_CALLBACK_GREEN');

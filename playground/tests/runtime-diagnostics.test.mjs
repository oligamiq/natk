import test from 'node:test';
import assert from 'node:assert/strict';
import {executePure} from '../wasm.mjs';
import {
  createRuntimeDiagnosticMap, validateRuntimeDiagnosticMap, embedRuntimeDiagnosticMap,
  executeWebReported, NatkRuntimeError, locateStackTrap
} from '../runtime-diagnostics.mjs';

import {fixture,src,sources,header,name,section} from './runtime-diagnostics-fixtures.mjs';
async function mapped(options={}){
  const f=fixture(options);
  return {...f,map:await createRuntimeDiagnosticMap(f.wasm,{mode:options.mode??'callback',sources,sites:f.sites})};
}
const clone=x=>JSON.parse(JSON.stringify(x));

test('callback reports exact typed site and pure runner stays import-denying',async()=>{
  const {wasm,map}=await mapped();
  await assert.rejects(executePure(wasm),/denies import/);
  await assert.rejects(executeWebReported(wasm,map),e=>{
    assert(e instanceof NatkRuntimeError);
    assert.equal(e.siteId,1);
    assert.equal(e.reason,'overflow');
    assert.equal(e.source,'<entry>');
    assert.deepEqual([e.start,e.end],[15,18]);
    assert.equal(e.wasmOffset,map.sites[0][2]);
    return true;
  });
});

test('callback bounds is distinct and returning host still traps',async()=>{
  const {wasm,map}=await mapped({reason:2});
  await assert.rejects(executeWebReported(wasm,map),e=>e instanceof NatkRuntimeError&&e.reason==='bounds');
  const module=await WebAssembly.compile(wasm);
  let seen=0;
  const instance=await WebAssembly.instantiate(module,{'natk.runtime.diagnostics.v1':{panic(id){seen=id;}}});
  assert.throws(()=>instance.exports._start(),WebAssembly.RuntimeError);
  assert.equal(seen,1);
});

test('successful reporting profile is unchanged and callback is never called',async()=>{
  const {wasm,map}=await mapped({fail:false});
  assert.equal(await executeWebReported(wasm,map),'42');
});

test('external hash, sites, callback signature and unlisted calls are checked',async()=>{
  const {wasm,map}=await mapped();
  const wrongHash=clone(map);wrongHash.artifact_sha256='0'.repeat(64);
  await assert.rejects(validateRuntimeDiagnosticMap(wasm,wrongHash),/hash/);
  await assert.rejects(validateRuntimeDiagnosticMap(wasm,map,{sources:[['<entry>',src+' ']]}),/source identity/);
  const wrongOffset=clone(map);wrongOffset.sites[0][2]--;
  await assert.rejects(validateRuntimeDiagnosticMap(wasm,wrongOffset),/site|trap|unlisted callback/);
  const wrongReason=clone(map);wrongReason.sites[0][3]=2;
  await assert.rejects(validateRuntimeDiagnosticMap(wasm,wrongReason),/reason|guard/);
  const wrongSpan=clone(map);wrongSpan.sites[0][6]=99;
  await assert.rejects(validateRuntimeDiagnosticMap(wasm,wrongSpan),/span/);
  const missing=clone(map);missing.sites=[];
  await assert.rejects(validateRuntimeDiagnosticMap(wasm,missing),/callback|site/);
  const bad=fixture({wrongSignature:true});
  await assert.rejects(createRuntimeDiagnosticMap(bad.wasm,{mode:'callback',sources,sites:bad.sites}),/callback signature/);
  const unlisted=fixture({extraCallback:true});
  await assert.rejects(createRuntimeDiagnosticMap(unlisted.wasm,{mode:'callback',sources,sites:unlisted.sites}),/unlisted callback/);
});

test('stack map does not change Wasm bytes, and only exact first Wasm fault is localized',async()=>{
  const {wasm,map}=await mapped({mode:'stack'});
  const before=wasm.slice();
  assert.deepEqual(wasm,before);
  await validateRuntimeDiagnosticMap(wasm,map);
  const offset=map.sites[0][2].toString(16);
  const exact={stack:'RuntimeError: unreachable\n at wasm-function[0]:0x'+offset};
  assert.equal(locateStackTrap(exact,map)?.[0],1);
  const innerUnknown={stack:'RuntimeError: unreachable\n at wasm-function[3]:0x10\n at wasm-function[0]:0x'+offset};
  assert.equal(locateStackTrap(innerUnknown,map),null);
  assert.equal(locateStackTrap({stack:'unknown engine'},map),null);
  assert.equal(locateStackTrap({stack:'RuntimeError: wasm-function[0]:0x'+offset},map),null);
  assert.equal(locateStackTrap({stack:'RuntimeError: error\n at unrelated (file.js:1:2)\n at wasm-function[0]:0x'+offset},map),null);
  await assert.rejects(executeWebReported(wasm,map),e=>e instanceof WebAssembly.RuntimeError || (e instanceof NatkRuntimeError&&e.siteId===1));
  assert.deepEqual(wasm,before);
});

test('optional embedded map has noncircular code binding and exact final artifact hash',async()=>{
  const {wasm,map}=await mapped();
  const embedded=await embedRuntimeDiagnosticMap(wasm,map);
  assert(embedded.wasm.length>wasm.length);
  assert.equal(embedded.map.code_sha256,map.artifact_sha256);
  assert.notEqual(embedded.map.artifact_sha256,map.artifact_sha256);
  assert.deepEqual(await validateRuntimeDiagnosticMap(embedded.wasm,embedded.map),embedded.map);
  assert.deepEqual(await validateRuntimeDiagnosticMap(embedded.wasm),embedded.map);
  await assert.rejects(executeWebReported(embedded.wasm),e=>e instanceof NatkRuntimeError&&e.siteId===1);
  const wrong=clone(embedded.map);wrong.sources[0][1]='0'.repeat(64);
  await assert.rejects(validateRuntimeDiagnosticMap(embedded.wasm,wrong),/embedded.*map/);
  const nullSection=section(0,[...name('natk.runtime-diagnostics.v1'),...new TextEncoder().encode('null')]);
  const invalid=Uint8Array.from([...wasm,...nullSection]);
  const invalidMap={...map,artifact_sha256:Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',invalid)),v=>v.toString(16).padStart(2,'0')).join('')};
  await assert.rejects(validateRuntimeDiagnosticMap(invalid,invalidMap),/embedded.*map/);
});

test('no surviving sites permit a callback mode with zero imports',async()=>{
  // Actual minimal pure Wasm with no trap.
  const wasm=Uint8Array.from([...header,...section(1,[1,0x60,0,1,0x7e]),...section(3,[1,0]),...section(7,[1,...name('_start'),0,0]),...section(10,[1,4,0,0x42,42,0x0b])]);
  assert(WebAssembly.validate(wasm));
  const map=await createRuntimeDiagnosticMap(wasm,{mode:'callback',sources,sites:[]});
  assert.equal(await executeWebReported(wasm,map),'42');
});

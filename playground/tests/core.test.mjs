import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import {pathToFileURL} from 'node:url';
import { createHash } from 'node:crypto';
import { frame, locate, decodeStatus } from '../bundle.mjs';
import { createBacking } from '../host.mjs';
import { validatePure, executePure } from '../wasm.mjs';
const dist=process.env.NATK_DIST;
const packageProof=dist?JSON.parse(await fs.readFile(path.join(dist,'compiler-proof.json'),'utf8')):null;
const {compileSource,COMPILER_SHA256,COMPILER_SIZE,COMPILER_REVISION}=dist
 ? await import(pathToFileURL(path.resolve(dist,'compile.mjs')).href)
 : await import('../compile.mjs');
const evidence=process.env.NATK_EVIDENCE;
const fixture=async name=>new Uint8Array(await fs.readFile(path.join(evidence,'samples',name)));
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');

test('UTF8 framing and sorted modules; source offsets map by bytes',()=>{
 const b=frame('fn main() -> u64 { 42 }',[{path:'z',source:'// z'},{path:'a',source:'// 日本'}]);
 const expected='\n23\nfn main() -> u64 { 42 }\n@\na\n9\n// 日本\n@\nz\n4\n// z\n@\n';
 assert.equal(new TextDecoder().decode(b.bytes),expected);
 const e=b.entries[1];
 assert.equal(locate(b,e.start+4).path,'a');
 assert.equal(locate(b,e.start+4).byteOffset,4);
 assert.throws(()=>frame('x',[{path:'bad\nname',source:'x'}]),/module path/);
 assert.throws(()=>frame('x',[{path:'a',source:'x'},{path:'a',source:'y'}]),/duplicate/);
 assert.throws(()=>frame('x'.repeat(65536)),/source budget/);
});
test('decode actual status fields',()=>{
 const b=frame('fn main()->u64{return false;}');
 const d=decodeStatus(4398046530861n,b);
 assert.equal(d.code,301);assert.equal(d.start,19);assert.equal(d.end,32);
 assert.equal(d.location.path,'<entry>');assert.equal(d.location.byteOffset,15);
 assert.equal(decodeStatus(801n,b).location,null);
});
test('host ownership and 3-word capacity, no stale reads',()=>{
 const h=createBacking(new Uint8Array([12,22]),{words:3,maxOutput:3,maxDiagnosticWords:4});
 const i=h.imports['natk.input.v1'],s=h.imports['natk.storage.v1'];
 assert.deepEqual(i.input_open(),[0n,1n]);assert.deepEqual(i.input_open(),[1n,1n]);
 assert.deepEqual(i.input_byte(1n,1n),[22n,1n]);assert.throws(()=>i.input_byte(1n,-1n));
 i.input_close(1n);assert.throws(()=>i.input_len(1n));
 assert.deepEqual(s.provider_open(),[0n,2n]);
 assert.deepEqual(s.block_alloc(2n,4n),[1n,1n,2n]);assert.deepEqual(s.block_alloc(2n,-1n),[1n,1n,2n]);
 const [,b]=s.block_alloc(2n,3n);
 assert.deepEqual(s.block_get(b,0n),[1n,1n,b]);assert.deepEqual(s.block_set(b,0n,8n),[1n,1n,b]);
 assert.deepEqual(s.block_push(b,-1n),[0n,0n,b]);assert.deepEqual(s.block_get(b,0n),[0n,-1n,b]);
 assert.deepEqual(s.block_truncate(b,0n),[0n,0n,b]);assert.deepEqual(s.block_get(b,0n),[1n,1n,b]);
 assert.deepEqual(s.provider_close(2n),[1n,2n]);
 s.block_close(b);assert.throws(()=>s.block_len(b));
 const [,c]=s.block_alloc(2n,1n);assert.notEqual(b,c);s.block_close(c);
 assert.deepEqual(s.provider_close(2n),[0n,0n]);assert.deepEqual(h.finish(),{wasm:null,diagnostics:[]});
});
test('publication capacity, returned ownership and diagnostics validation',()=>{
 const h=createBacking(new Uint8Array(30),{words:16,maxOutput:2,maxDiagnosticWords:8});
 const s=h.imports['natk.storage.v1'],o=h.imports['natk.output.v1'],d=h.imports['natk.diag.v1'];
 s.provider_open();const [,b]=s.block_alloc(2n,4n);
 s.block_push(b,256n);assert.deepEqual(o.block_publish(b),[1n,b]);
 s.block_set(b,0n,0n);s.block_push(b,97n);s.block_push(b,1n);
 assert.deepEqual(o.block_publish(b),[1n,b]);s.block_truncate(b,2n);
 assert.deepEqual(o.block_publish(b),[0n,0n]);assert.throws(()=>s.block_len(b));
 const [,bad]=s.block_alloc(2n,4n);for(const n of [3n,106n,1n,2n])s.block_push(bad,n);
 assert.deepEqual(d.block_report(bad),[1n,bad]);s.block_close(bad);
 const [,good]=s.block_alloc(2n,4n);for(const n of [1n,106n,1n,2n])s.block_push(good,n);
 assert.deepEqual(d.block_report(good),[0n,0n]);assert.throws(()=>h.finish(),/settled/);
 s.provider_close(2n);const r=h.finish();assert.deepEqual([...r.wasm],[0,97]);assert.deepEqual(r.diagnostics,[{property:1,status:106,start:1,end:2}]);
});
test('actual compiler emits byte-identical golden, warnings and rejects invalid',async()=>{
 const compiler=new Uint8Array(await fs.readFile(path.join(evidence,'stage1.wasm')));
 assert.equal(sha(compiler),COMPILER_SHA256);assert.equal(compiler.length,COMPILER_SIZE);
 if(packageProof){
  assert.equal(COMPILER_SHA256,packageProof.sha256);assert.equal(COMPILER_REVISION,packageProof.revision);
  assert.equal(COMPILER_SIZE,packageProof.size);assert.deepEqual(packageProof.fixed_point_stages,[1,2,3]);
  assert.equal(sha(await fixture('arith.stage1.wasm')),packageProof.native_sample_sha256.arith);
  assert.equal(sha(await fixture('expect_warning.stage1.wasm')),packageProof.native_sample_sha256.expect_warning);
 }else assert.equal(COMPILER_SHA256,'8034d4f37f2d674ffd5117f07300104ab6c9b9ce85bae9f56cafdc1149e3e322');
 const a=await compileSource(compiler,'use arithmetic::square; fn main()->u64 {let mut n:u64=4;while n<8{n=n+1;}return square(n)+2;}',[{path:'arithmetic',source:'pub fn square(n:u64)->u64{return n*n;}'}]);
 assert.equal(a.status,0n);assert.deepEqual(a.wasm,await fixture('arith.stage1.wasm'));assert.equal(await executePure(a.wasm),'66');
 const bad=await compileSource(compiler,'fn main()->u64{return false;}');assert.equal(bad.status,4398046530861n);assert.equal(bad.wasm,null);
 const warn=await compileSource(compiler,'#[expect(computation)]fn main()->u64{let mut x:u64=6;x*7}');assert.deepEqual(warn.wasm,await fixture('expect_warning.stage1.wasm'));assert.equal(warn.diagnostics.length,1);assert.equal(await executePure(warn.wasm),'42');
 const syntax=await compileSource(compiler,'fn main( {');assert.notEqual(syntax.status,0n);assert.equal(syntax.wasm,null);
 const corrupted=compiler.slice();corrupted[100]^=1;await assert.rejects(compileSource(corrupted,'fn main()->u64{42}'),/hash mismatch/);
 const limit=await compileSource(compiler,'fn main()->u64{return 42;}',[],{words:1});
 assert.notEqual(limit.status,0n);assert.equal(limit.wasm,null);
});
test('pure execution gate denies imports, memory, table and start before instantiation',async()=>{
 const header=[0,97,115,109,1,0,0,0];
 const m=(...bytes)=>new Uint8Array([...header,...bytes]);
 // Construct valid small untrusted Wasm modules for the gate (not compilation substitutes).
 await assert.rejects(validatePure(m(2,7,1,1,120,1,121,0,0)),/import/);
 await assert.rejects(validatePure(m(5,3,1,0,1)),/memory/);
 await assert.rejects(validatePure(m(4,4,1,112,0,1)),/table/);
 await assert.rejects(validatePure(m(8,1,0)),/start/);
 await assert.rejects(validatePure(m(7,1,0)),/entry|export/);
});

test('host-call cap and publication maximum fail safely',()=>{
 const h=createBacking(new Uint8Array([1]),{maxHostCalls:1});
 const i=h.imports['natk.input.v1'];i.input_open();assert.throws(()=>i.input_len(1n),/call budget/);
 const d=createBacking(new Uint8Array([1]),{words:0});const s=d.imports['natk.storage.v1'];
 s.provider_open();assert.deepEqual(s.block_alloc(2n,1n),[1n,1n,2n]);s.provider_close(2n);
 assert.deepEqual(d.finish(),{wasm:null,diagnostics:[]});
});

test('pinned native selfhost does not claim stdout support',async()=>{
 const compiler=new Uint8Array(await fs.readFile(path.join(evidence,'stage1.wasm')));
 const root=new URL('../../',import.meta.url);
 const files=[['core::result','library/core/result.nk'],['std::io','library/std/io/mod.nk'],['std::io::stdio','library/std/io/stdio.nk'],['std::io::writer','library/std/io/writer.nk'],['std::io::error','library/std/io/error.nk'],['std::io::buffer','library/std/io/buffer.nk']];
 const modules=await Promise.all(files.map(async([path,f])=>({path,source:await fs.readFile(new URL(f,root),'utf8')})));
 const r=await compileSource(compiler,await fs.readFile(new URL('examples/codes/hello-world.nk',root),'utf8'),modules);
 if(packageProof){
  // Current compiler can improve; the Playground pure host must never gain
  // implicit I/O. No claim that today's failure has the historic error code.
  if(r.status!==0n)assert.equal(r.wasm,null);
  else await assert.rejects(validatePure(r.wasm),/import|pure execution denies/);
 }else{
  assert.equal(r.status,206158431682699n);assert.equal(r.wasm,null);
  assert.equal(r.error.code,139);assert.equal(r.error.location.path,'std::io::error');
 }
});

import test from 'node:test';
import assert from 'node:assert/strict';
import {createBacking} from '../host.mjs';
const enc=new TextEncoder();
const source=enc.encode('@web-stack\n6\nabcdef\n@\n');
function report(words,options={runtimeReporting:'stack'},input=source){
  const backing=createBacking(input,options);
  const s=backing.imports['natk.storage.v1'],d=backing.imports['natk.diag.v1'];
  s.provider_open();
  const [,h]=s.block_alloc(2n,BigInt(words.length));
  for(const w of words)s.block_push(h,BigInt(w));
  const status=d.block_report(h);
  if(status[0]===1n)s.block_close(h);
  assert.deepEqual(s.provider_close(2n),[0n,0n]);
  return {status:status[0],result:backing.finish()};
}
const tagged=[0,1,0,1,0,2,0,11,1,1,13,16];
test('versioned Web sideband separates warnings from exact physical source rows',()=>{
  const r=report([1,106,13,14,...tagged]);
  assert.equal(r.status,0n);
  assert.deepEqual(r.result.diagnostics,[{property:1,status:106,start:13,end:14}]);
  assert.equal(r.result.runtimeReporting,'stack');
  assert.deepEqual(r.result.runtimeSites,[{id:1,functionIndex:0,offset:11,reason:1,start:13,end:16}]);
  assert.equal(report([0,1,0,0]).result.runtimeReporting,'stack');
});
test('tagged diagnostics require explicitly authorized matching Web root',()=>{
  assert.equal(report(tagged,{}).status,1n);
  assert.throws(()=>createBacking(enc.encode('@core-release\n0\n\n@\n'),{runtimeReporting:'stack'}),/explicit matching Web request/);
  assert.equal(report([1,106,13,14]).status,1n,'missing versioned success header');
});
test('malformed and oversized sideband rows are rejected before transfer',()=>{
  const invalid=[
    [0,2,0,1,...tagged.slice(4)],
    [0,1,1,1,...tagged.slice(4)],
    [0,1,0,2,...tagged.slice(4)],
    [0,1,0,1,0,3,...tagged.slice(6)],
    [0,1,0,1,0,2,0,11,2,1,13,16],
    [0,1,0,1,0,2,0,11,1,3,13,16],
    [0,1,0,1,0,2,0,11,1,1,16,13],
    [0,1,0,1,0,2,0,11,1,1,13,99],
    [0,1,0,2,...tagged.slice(4),0,2,0,10,2,1,13,16],
    [0,1,0,1,...tagged.slice(4),1,106,13,14],
  ];
  for(const words of invalid){const r=report(words);assert.equal(r.status,1n,JSON.stringify(words));assert.equal(r.result.runtimeReporting,null);}
  assert.equal(report(tagged,{runtimeReporting:'stack',maxOutput:10}).status,1n);
  assert.equal(report(tagged,{runtimeReporting:'stack',maxDiagnosticWords:4}).status,1n);
});

test('callback sideband requires explicit callback root and mode, stack remains distinct',()=>{
  for(const root of ['@web-callback','@web-callback-dbg']){
    const input=enc.encode(root+'\n6\nabcdef\n@\n');
    const options={runtimeReporting:'callback'};
    const words=tagged.slice();words[2]=1;
    const r=report(words,options,input);
    assert.equal(r.status,0n);assert.equal(r.result.runtimeReporting,'callback');
    assert.equal(report([0,1,1,0],options,input).result.runtimeReporting,'callback');
    assert.equal(report(tagged,options,input).status,1n);
    assert.equal(report(words,{},input).status,1n);
    assert.throws(()=>createBacking(input,{runtimeReporting:'stack'}),/matching Web request/);
    assert.equal(report(words).status,1n);
  }
});

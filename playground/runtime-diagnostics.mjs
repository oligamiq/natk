// Explicit Web reporting ABI. Deliberately not used by executePure or by
// ordinary compiler workers until a verified compiler supplies these maps.
import {LIMITS} from './host.mjs';
import {MAX_SOURCE_BYTES} from './bundle.mjs';

export const CALLBACK_MODULE='natk.runtime.diagnostics.v1';
export const CALLBACK_NAME='panic';
const SECTION_NAME='natk.runtime-diagnostics.v1';
const encoder=new TextEncoder(),decoder=new TextDecoder('utf-8',{fatal:true});
const hexPattern=/^[0-9a-f]{64}$/;
const sourcePathPattern=/^[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*$/;
const reasons=Object.freeze({1:'overflow',2:'bounds'});
const messages=Object.freeze({1:'checked unsigned arithmetic overflow or underflow',2:'byte index out of bounds'});
const demand=(p,m)=>{if(!p)throw Error(m);};
const integer=(n,max=0xffffffff)=>Number.isSafeInteger(n)&&n>=0&&n<=max;
const bytesEqual=(a,b)=>a.length===b.length&&a.every((v,i)=>v===b[i]);
const exactKeys=(value,keys)=>value&&typeof value==='object'&&!Array.isArray(value)
  &&Object.keys(value).length===keys.length&&keys.every(k=>Object.hasOwn(value,k));
async function sha(bytes){
  const hash=await crypto.subtle.digest('SHA-256',bytes);
  return Array.from(new Uint8Array(hash),v=>v.toString(16).padStart(2,'0')).join('');
}
function reader(bytes,start=0,end=bytes.length){
  let p=start;
  function byte(){demand(p<end,'truncated diagnostic Wasm');return bytes[p++];}
  function u32(){let n=0;for(let i=0;i<5;i++){const b=byte();demand(i!==4||b<=15,'invalid Wasm u32 LEB');n+=(b&127)*2**(7*i);if(!(b&128))return n;}throw Error('unterminated Wasm u32 LEB');}
  function signed(bits){
    let value=0n;
    for(let i=0;i<Math.ceil(bits/7);i++){
      const b=byte();value|=BigInt(b&127)<<BigInt(7*i);
      if(!(b&128)){
        if(b&64)value|=(-1n)<<BigInt(7*(i+1));
        return BigInt.asIntN(bits,value);
      }
    }
    throw Error('unterminated Wasm signed LEB');
  }
  function take(n){demand(integer(n)&&p+n<=end,'truncated diagnostic Wasm section');const result=bytes.subarray(p,p+n);p+=n;return result;}
  function sub(n){const at=p;take(n);return reader(bytes,at,p);}
  function name(){return decoder.decode(take(u32()));}
  return {byte,u32,signed,take,sub,name,position:()=>p,remaining:()=>end-p,done:()=>p===end};
}
const INTEGER_TYPES=new Set([0x7e,0x7f]);
const NO_IMMEDIATE=new Set([
  0x00,0x05,0x0b,0x0f,0x1a,0x45,0x46,0x47,0x50,0x51,0x52,
  0x54,0x56,0x58,0x5a,0x7c,0x7d,0x7e,0x80,0x82,0x83,0x84,0x85,0x86,0x88,0xa7,0xad
]);
function operators(body){
  const localCount=body.u32();demand(localCount<=body.remaining(),'invalid Web local declaration count');
  for(let j=0;j<localCount;j++){
    body.u32();demand(INTEGER_TYPES.has(body.byte()),'non-integer local in Web reporting profile');
  }
  const out=[];
  while(!body.done()){
    const offset=body.position(),op=body.byte();let arg=null;
    if(op===2||op===3||op===4){
      arg=body.byte();demand(arg===0x40||INTEGER_TYPES.has(arg),'invalid Web block type');
    }else if(op===0x0c||op===0x0d||op===0x10||op===0x20||op===0x21){
      arg=body.u32();
    }else if(op===0x41||op===0x42){
      const value=body.signed(op===0x41?32:64);
      // Only an i32 constant immediately consumed by panic is a site ID.
      if(op===0x41)arg=Number(value);
    }else{
      demand(NO_IMMEDIATE.has(op),'unverified Web reporting opcode 0x'+op.toString(16));
    }
    out.push({offset,op,arg});
  }
  return out;
}

function parseWasm(bytes){
  demand(bytes instanceof Uint8Array&&bytes.length>=8&&bytes.length<=LIMITS.maxOutput,'invalid Web reporting Wasm byte budget');
  demand(WebAssembly.validate(bytes),'invalid Web reporting Wasm');
  const r=reader(bytes);
  demand(bytesEqual(r.take(8),[0,97,115,109,1,0,0,0]),'invalid Core Wasm header');
  const types=[],functions=[],bodies=[],imports=[];
  let entry=null,embedded=null,embeddedPayload=null,stripped=bytes;
  while(!r.done()){
    const start=r.position(),id=r.byte(),section=r.sub(r.u32());
    if(id===0){
      demand(embedded===null&&r.done(),'diagnostic custom section must be unique and trailing');
      demand(section.name()===SECTION_NAME,'unknown Web reporting custom section');
      embeddedPayload=section.take(section.remaining());
      try{embedded=JSON.parse(decoder.decode(embeddedPayload));}
      catch{throw Error('invalid embedded diagnostic map JSON');}
      demand(embedded!==null&&typeof embedded==='object'&&!Array.isArray(embedded),'invalid embedded diagnostic map');
      stripped=bytes.subarray(0,start);
    }else if(id===1){
      const n=section.u32();demand(n<=section.remaining(),'invalid Web type count');
      for(let i=0;i<n;i++){
        demand(section.byte()===0x60,'non-function Web type');
        const params=Array.from(section.take(section.u32()));
        const results=Array.from(section.take(section.u32()));
        demand(params.every(t=>INTEGER_TYPES.has(t))&&results.every(t=>INTEGER_TYPES.has(t))&&results.length<=16,'non-integer Web signature');
        types.push({params,results});
      }
    }else if(id===2){
      const n=section.u32();demand(n===1,'Web reporting permits only one callback import');
      for(let i=0;i<n;i++){
        const module=section.name(),name=section.name(),kind=section.byte();
        demand(module===CALLBACK_MODULE&&name===CALLBACK_NAME&&kind===0,'unexpected Web reporting import');
        imports.push(section.u32());
      }
    }else if(id===3){
      const n=section.u32();demand(n<=section.remaining(),'invalid Web function count');
      for(let i=0;i<n;i++)functions.push(section.u32());
    }else if(id===7){
      demand(section.u32()===1&&entry===null,'Web reporting requires exactly one export');
      demand(section.name()==='_start'&&section.byte()===0,'invalid Web reporting entry export');
      entry=section.u32();
    }else if(id===10){
      const n=section.u32();demand(n<=section.remaining(),'invalid Web code count');
      for(let i=0;i<n;i++)bodies.push(operators(section.sub(section.u32())));
    }else{
      throw Error('Web reporting denies section '+id);
    }
    demand(section.done(),'trailing bytes in Web reporting section '+id);
  }
  demand(functions.length===bodies.length&&entry!==null&&entry>=imports.length,'invalid Web reporting function table');
  const sig=types[functions[entry-imports.length]];
  demand(sig&&sig.params.length===0&&sig.results.length<=1,'invalid Web reporting _start signature');
  for(const ty of functions)demand(types[ty]!==undefined,'invalid Web reporting function type');
  if(imports.length){
    const ty=types[imports[0]];
    demand(ty&&bytesEqual(ty.params,[0x7f])&&ty.results.length===0,'invalid callback signature');
  }
  return {imports,bodies,sig,embedded,embeddedPayload,stripped};
}

const CORE_KEYS=['version','mode','code_sha256','sources','sites'];
function mapShape(value,external=true){
  demand(exactKeys(value,external?[...CORE_KEYS,'artifact_sha256']:CORE_KEYS)&&value.version===1,'invalid runtime diagnostic map schema');
  demand(value.mode==='callback'||value.mode==='stack','invalid runtime diagnostic mode');
  demand(typeof value.code_sha256==='string'&&hexPattern.test(value.code_sha256),'invalid diagnostic code hash');
  if(external)demand(typeof value.artifact_sha256==='string'&&hexPattern.test(value.artifact_sha256),'invalid diagnostic artifact hash');
  demand(Array.isArray(value.sources)&&value.sources.length>0&&value.sources.length<=65,'invalid diagnostic source count');
  const names=new Set();
  let total=0;
  const sources=value.sources.map((row,i)=>{
    demand(Array.isArray(row)&&row.length===3,'invalid diagnostic source identity');
    const [name,hash,length]=row;
    demand(typeof name==='string'&&(i===0?name==='<entry>':name.length<=128&&sourcePathPattern.test(name))&&!names.has(name),'invalid diagnostic source name');
    demand(typeof hash==='string'&&hexPattern.test(hash)&&integer(length,MAX_SOURCE_BYTES),'invalid diagnostic source identity');
    names.add(name);total+=length;
    demand(total<=MAX_SOURCE_BYTES,'diagnostic source budget exceeded');
    return [name,hash,length];
  });
  demand(Array.isArray(value.sites)&&value.sites.length<=MAX_SOURCE_BYTES,'invalid diagnostic site count');
  let lastFunction=-1,lastOffset=-1;
  const sites=value.sites.map((row,i)=>{
    demand(Array.isArray(row)&&row.length===7,'invalid diagnostic site row');
    const [id,fn,offset,reason,source,start,end]=row;
    demand(id===i+1&&integer(id,0x7fffffff)&&integer(fn)&&integer(offset,LIMITS.maxOutput-1),'invalid diagnostic site ID or offset');
    demand(fn>lastFunction||(fn===lastFunction&&offset>lastOffset),'unordered or duplicate diagnostic site');
    lastFunction=fn;lastOffset=offset;
    demand(reason===1||reason===2,'unknown diagnostic reason');
    demand(integer(source,sources.length-1)&&integer(start)&&integer(end)&&start<end&&end<=sources[source][2],'invalid diagnostic source span');
    return [id,fn,offset,reason,source,start,end];
  });
  const output={version:1,mode:value.mode,code_sha256:value.code_sha256,sources,sites};
  if(external)output.artifact_sha256=value.artifact_sha256;
  return output;
}
function sameMap(a,b){
  return a.version===b.version&&a.mode===b.mode&&a.code_sha256===b.code_sha256&&
    JSON.stringify(a.sources)===JSON.stringify(b.sources)&&JSON.stringify(a.sites)===JSON.stringify(b.sites);
}
function guardShape(ops,index,reason,mode,id){
  // Check the actual original cold check If and its entire selected body.
  // No structural trap can become a callback site solely by opcode 0.
  let guard,opener;
  if(mode==='callback'){
    const constant=ops[index-2],call=ops[index-1];
    demand(constant?.op===0x41&&constant.arg===id&&call?.op===0x10&&call.arg===0,'diagnostic site callback ID/call mismatch');
    opener=ops[index-3];guard=ops[index-4];
  }else{
    opener=ops[index-1];guard=ops[index-2];
  }
  demand(opener?.op===4&&opener.arg===0x40&&ops[index+1]?.op===0x0b,'diagnostic site is not the whole guarded check trap');
  const prior=ops[index-(mode==='callback'?5:3)];
  demand(reason===2?guard?.op===0x5a:
    guard?.op===0x54||guard?.op===0x56||(guard?.op===0x45&&prior?.op===0x50),'diagnostic reason/guard mismatch');
}
function verifySites(parsed,map){
  const mustImport=map.mode==='callback'&&map.sites.length>0;
  demand(parsed.imports.length===(mustImport?1:0),'diagnostic callback import/site mismatch');
  const sites=new Map(map.sites.map(row=>[row[2],row]));
  const seen=new Set(),callbackCalls=new Set();
  for(let body=0;body<parsed.bodies.length;body++){
    const fn=body+parsed.imports.length,ops=parsed.bodies[body];
    for(let index=0;index<ops.length;index++){
      const op=ops[index],row=sites.get(op.offset);
      if(row){
        demand(fn===row[1]&&op.op===0,'diagnostic site does not name the actual final trap');
        guardShape(ops,index,row[3],map.mode,row[0]);
        seen.add(op.offset);
        if(mustImport)callbackCalls.add(ops[index-1].offset);
      }
      if(mustImport&&op.op===0x10&&op.arg===0){
        // The following trap is the only legal consumer of this callback.
        demand(sites.has(ops[index+1]?.offset),'unlisted callback invocation');
      }
    }
  }
  demand(seen.size===sites.size,'diagnostic site is not a final opcode boundary');
  if(mustImport)demand(callbackCalls.size===sites.size,'diagnostic callback coverage mismatch');
}
function freezeMap(map){
  for(const row of [...map.sources,...map.sites])Object.freeze(row);
  Object.freeze(map.sources);Object.freeze(map.sites);return Object.freeze(map);
}

export async function verifyRuntimeDiagnosticSources(map,sources){
  demand(Array.isArray(sources)&&sources.length===map.sources.length,'diagnostic source identity count mismatch');
  const captured=[];
  let total=0;
  for(let i=0;i<sources.length;i++){
    const input=sources[i],expected=map.sources[i];
    demand(Array.isArray(input)&&input.length===2&&typeof input[1]==='string'&&input[1].isWellFormed(),'invalid diagnostic source identity');
    const [path,source]=input,bytes=encoder.encode(source);
    total+=bytes.length;demand(total<=MAX_SOURCE_BYTES,'diagnostic source budget exceeded');
    demand(path===expected[0]&&bytes.length===expected[2],'diagnostic source identity path or length mismatch');
    captured.push(bytes);
  }
  for(let i=0;i<captured.length;i++)demand(await sha(captured[i])===map.sources[i][1],'diagnostic source identity hash mismatch');
  for(const row of map.sites){
    const bytes=captured[row[4]];
    for(const at of [row[5],row[6]])
      demand(at===bytes.length||(bytes[at]&0xc0)!==0x80,'diagnostic source span splits UTF-8');
  }
}
export async function validateRuntimeDiagnosticMap(bytes,external,{sources}={}){
  // Copy caller-provided bytes and metadata before the asynchronous digest.
  // The normalized map never retains mutable caller references.
  demand(bytes instanceof Uint8Array,'invalid runtime diagnostic artifact');
  const snapshot=bytes.slice();
  const supplied=external===undefined?null:mapShape(external);
  const parsed=parseWasm(snapshot);
  const embedded=parsed.embedded===null?null:mapShape(parsed.embedded,false);
  if(embedded)demand(bytesEqual(encoder.encode(JSON.stringify(embedded)),parsed.embeddedPayload),'noncanonical embedded diagnostic map');
  demand(supplied||embedded,'runtime diagnostic map is missing');
  const [artifactHash,codeHash]=await Promise.all([sha(snapshot),sha(parsed.stripped)]);
  if(supplied)demand(supplied.artifact_sha256===artifactHash,'diagnostic artifact hash mismatch');
  const chosen=supplied??{...embedded,artifact_sha256:artifactHash};
  demand(chosen.code_sha256===codeHash,'diagnostic code hash mismatch');
  if(embedded)demand(sameMap(chosen,embedded),'embedded diagnostic map differs from external map');
  verifySites(parsed,chosen);
  if(sources!==undefined)await verifyRuntimeDiagnosticSources(chosen,sources);
  return freezeMap(chosen);
}
export async function createRuntimeDiagnosticMap(bytes,{mode,sources,sites}){
  demand(bytes instanceof Uint8Array,'invalid runtime diagnostic artifact');
  const snapshot=bytes.slice();
  demand(Array.isArray(sources)&&sources.length>0&&sources.length<=65,'invalid diagnostic source count');
  demand(Array.isArray(sites),'invalid diagnostic site rows');
  const capturedSites=sites.map(row=>{demand(Array.isArray(row),'invalid diagnostic site row');return row.slice();});
  const actualSources=[];
  let total=0;
  for(const input of sources){
    demand(Array.isArray(input)&&input.length===2&&typeof input[1]==='string'&&input[1].isWellFormed(),'invalid diagnostic source');
    const [path,source]=input,encoded=encoder.encode(source);
    total+=encoded.length;demand(total<=MAX_SOURCE_BYTES,'diagnostic source budget exceeded');
    actualSources.push({path,encoded});
  }
  // Source offsets use UTF-8 bytes, never split a continuation byte.
  for(const row of capturedSites){
    const bytes=actualSources[row[4]]?.encoded;
    if(bytes&&integer(row[5],bytes.length)&&integer(row[6],bytes.length)){
      for(const at of [row[5],row[6]])
        demand(at===bytes.length||(bytes[at]&0xc0)!==0x80,'diagnostic source span splits UTF-8');
    }
  }
  const parsed=parseWasm(snapshot);
  demand(parsed.embedded===null,'create a diagnostic map before embedding');
  const hash=await sha(snapshot);
  const rows=await Promise.all(actualSources.map(async({path,encoded})=>[path,await sha(encoded),encoded.length]));
  return validateRuntimeDiagnosticMap(snapshot,{version:1,mode,artifact_sha256:hash,code_sha256:hash,sources:rows,sites:capturedSites});
}
const writeU32=n=>{const bytes=[];do{const part=n%128;n=Math.floor(n/128);bytes.push(part|(n?128:0));}while(n);return bytes;};
function combine(...parts){
  const out=new Uint8Array(parts.reduce((n,p)=>n+p.length,0));let offset=0;
  for(const part of parts){out.set(part,offset);offset+=part.length;}
  return out;
}
export async function embedRuntimeDiagnosticMap(bytes,map){
  demand(bytes instanceof Uint8Array,'invalid runtime diagnostic artifact');
  const snapshot=bytes.slice(),normalized=await validateRuntimeDiagnosticMap(snapshot,map);
  const parsed=parseWasm(snapshot);
  demand(parsed.embedded===null,'diagnostic map already embedded');
  const {artifact_sha256:ignored,...embedded}=normalized;
  const name=encoder.encode(SECTION_NAME),payload=encoder.encode(JSON.stringify(embedded));
  const content=combine(writeU32(name.length),name,payload);
  const wasm=combine(snapshot,[0],writeU32(content.length),content);
  demand(wasm.length<=LIMITS.maxOutput,'embedded diagnostic Wasm exceeds byte budget');
  const external={...embedded,artifact_sha256:await sha(wasm)};
  return {wasm,map:await validateRuntimeDiagnosticMap(wasm,external)};
}

export class NatkRuntimeError extends Error {
  constructor(row,map,cause){
    super(messages[row[3]],cause===undefined?undefined:{cause});
    this.name='NatkRuntimeError';
    this.siteId=row[0];this.functionIndex=row[1];this.wasmOffset=row[2];
    this.reason=reasons[row[3]];this.source=map.sources[row[4]][0];
    this.start=row[5];this.end=row[6];this.mode=map.mode;
  }
}
export function locateStackTrap(error,map){
  // V8-family recognized format only. If the first actual Wasm frame is
  // unrecognized or unmapped, never inspect caller frames for a match.
  if(typeof error?.stack!=='string')return null;
  for(const line of error.stack.split('\n')){
    if(!/^\s*at\s+/.test(line))continue;
    // Stack mode has no imports; an actual fault should be the first frame.
    // Do not accept a Wasm-looking string in the message or later JS caller.
    const match=line.match(/^\s*at\s+(?:[^()\r\n]+?\s+\()?(?:wasm:\/\/wasm\/[0-9a-f]+:)?wasm-function\[(\d+)\]:0x([0-9a-f]+)\)?\s*$/i);
    if(!match)return null;
    const fn=Number(match[1]),offset=Number.parseInt(match[2],16);
    if(!integer(fn)||!integer(offset,LIMITS.maxOutput-1))return null;
    return map.sites.find(row=>row[1]===fn&&row[2]===offset)??null;
  }
  return null;
}
export async function executeWebReported(bytes,map,options){
  demand(bytes instanceof Uint8Array,'invalid runtime diagnostic artifact');
  const snapshot=bytes.slice(),normalized=await validateRuntimeDiagnosticMap(snapshot,map,options);
  const parsed=parseWasm(snapshot);
  const module=await WebAssembly.compile(snapshot);
  const imports={};
  if(parsed.imports.length){
    const byId=new Map(normalized.sites.map(row=>[row[0],row]));
    imports[CALLBACK_MODULE]={[CALLBACK_NAME]:id=>{
      const row=byId.get(id);
      demand(row,'unknown diagnostic callback site ID');
      throw new NatkRuntimeError(row,normalized);
    }};
  }
  const instance=await WebAssembly.instantiate(module,imports);
  let value;
  try{value=instance.exports._start();}
  catch(error){
    if(normalized.mode==='stack'&&error instanceof WebAssembly.RuntimeError){
      const row=locateStackTrap(error,normalized);
      if(row)throw new NatkRuntimeError(row,normalized,error);
    }
    throw error;
  }
  if(parsed.sig.results.length===0)return '()';
  if(typeof value==='bigint')return BigInt.asUintN(64,value).toString();
  return String(value);
}

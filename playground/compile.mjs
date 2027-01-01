import {frame,decodeStatus,locate,PROPERTIES,MAX_SOURCE_BYTES} from './bundle.mjs';
import {createBacking} from './host.mjs';
export const COMPILER_SHA256='8034d4f37f2d674ffd5117f07300104ab6c9b9ce85bae9f56cafdc1149e3e322';
export const COMPILER_SIZE=394721;
export const WEB_REPORTING_SUPPORTED=false;
export const COMPILER_REVISION='597dffb8adeda9cadc18ef8b1731fe66855042f1';
async function verifiedCompiler(compiler){
  if(!(compiler instanceof Uint8Array)||compiler.length!==COMPILER_SIZE)throw Error('invalid compiler artifact size');
  const hash=await crypto.subtle.digest('SHA-256',compiler);
  const hex=Array.from(new Uint8Array(hash),v=>v.toString(16).padStart(2,'0')).join('');
  if(hex!==COMPILER_SHA256)throw Error('compiler artifact hash mismatch');
  return WebAssembly.compile(compiler);
}
export async function compileSource(compiler,source,modules=[],options={}){
  const module=await verifiedCompiler(compiler);
  const bundle=frame(source,modules);
  const backing=createBacking(bundle.bytes,options);
  const instance=await WebAssembly.instantiate(module,backing.imports);
  const status=BigInt.asUintN(64,instance.exports._start());
  const {wasm,diagnostics}=backing.finish();
  if(status!==0n){
    if(wasm||diagnostics.length)throw Error('compiler returned failure with publication');
    return {status,wasm:null,diagnostics:[],error:decodeStatus(status,bundle)};
  }
  if(!wasm||!WebAssembly.validate(wasm))throw Error('successful compiler did not publish valid Wasm');
  return {status,wasm,error:null,diagnostics:diagnostics.map(d=>({...d,name:PROPERTIES[Math.log2(d.property)],location:locate(bundle,d.start),endLocation:locate(bundle,d.end)}))};
}

// Explicit Web reporting route only. The ordinary compileSource API above
// remains import-free and does not silently acquire runtime capabilities.
export async function compileWebSource(compiler,source,modules=[],options={}){
  if(!WEB_REPORTING_SUPPORTED)throw Error('verified compiler package does not support Web reporting');
  const {createRuntimeDiagnosticMap,embedRuntimeDiagnosticMap}=await import('./runtime-diagnostics.mjs');
  const {runtimeReporting='callback',profile='release',embedDiagnosticMap=false,...budget}=options;
  if(!['callback','stack'].includes(runtimeReporting)||!['release','debug'].includes(profile)||typeof embedDiagnosticMap!=='boolean')
    throw Error('invalid Web reporting configuration');
  const marker='@web-'+runtimeReporting+(profile==='debug'?'-dbg':'');
  const bundle=frame(source,modules,MAX_SOURCE_BYTES,marker);
  const module=await verifiedCompiler(compiler),backing=createBacking(bundle.bytes,{...budget,runtimeReporting});
  const instance=await WebAssembly.instantiate(module,backing.imports);
  const status=BigInt.asUintN(64,instance.exports._start());
  const actual=backing.finish();
  if(status!==0n){
    if(actual.wasm||actual.diagnostics.length||actual.runtimeReporting||actual.runtimeSites.length)
      throw Error('compiler returned failure with publication');
    return {status,wasm:null,diagnostics:[],runtimeMap:null,error:decodeStatus(status,bundle)};
  }
  if(!actual.wasm||!WebAssembly.validate(actual.wasm)||actual.runtimeReporting!==runtimeReporting)
    throw Error('successful Web compiler did not publish a verified reporting artifact');
  const sources=bundle.entries.map(e=>[e.path,new TextDecoder('utf-8',{fatal:true}).decode(e.body)]);
  const sites=actual.runtimeSites.map(r=>{
    const sourceIndex=bundle.entries.findIndex(e=>r.start>=e.start&&r.end<=e.end);
    if(sourceIndex<0)throw Error('diagnostic site crosses source frame');
    const start=bundle.entries[sourceIndex].start;
    return [r.id,r.functionIndex,r.offset,r.reason,sourceIndex,r.start-start,r.end-start];
  });
  let wasm=actual.wasm,runtimeMap=await createRuntimeDiagnosticMap(wasm,{mode:runtimeReporting,sources,sites});
  if(embedDiagnosticMap){const embedded=await embedRuntimeDiagnosticMap(wasm,runtimeMap);wasm=embedded.wasm;runtimeMap=embedded.map;}
  const diagnostics=actual.diagnostics.map(d=>({...d,name:PROPERTIES[Math.log2(d.property)],location:locate(bundle,d.start),endLocation:locate(bundle,d.end),
      baseline:runtimeReporting==='callback'&&sites.length>0}));
  return {status,wasm,diagnostics,runtimeMap,error:null};
}

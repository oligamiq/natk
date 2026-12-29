import {frame,decodeStatus,locate,PROPERTIES} from './bundle.mjs';
import {createBacking} from './host.mjs';
export const COMPILER_SHA256='8034d4f37f2d674ffd5117f07300104ab6c9b9ce85bae9f56cafdc1149e3e322';
export const COMPILER_SIZE=394721;
export const COMPILER_REVISION='597dffb8adeda9cadc18ef8b1731fe66855042f1';
export async function compileSource(compiler,source,modules=[],options={}){
  if(!(compiler instanceof Uint8Array)||compiler.length!==COMPILER_SIZE)throw Error('invalid compiler artifact size');
  const hash=await crypto.subtle.digest('SHA-256',compiler);
  const hex=Array.from(new Uint8Array(hash),v=>v.toString(16).padStart(2,'0')).join('');
  if(hex!==COMPILER_SHA256)throw Error('compiler artifact hash mismatch');
  const bundle=frame(source,modules);
  const backing=createBacking(bundle.bytes,options);
  const module=await WebAssembly.compile(compiler);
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

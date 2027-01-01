import {compileSource,compileWebSource} from './compile.mjs';
self.onmessage=async event=>{
  try{
    const {compiler,source,modules,reporting='ordinary',embedDiagnosticMap=false,profile='release'}=event.data;
    const bytes=new Uint8Array(compiler);
    const result=reporting==='ordinary'?await compileSource(bytes,source,modules):await compileWebSource(bytes,source,modules,{runtimeReporting:reporting,embedDiagnosticMap,profile});
    self.postMessage({ok:true,result},result.wasm?[result.wasm.buffer]:[]);
  }catch(e){self.postMessage({ok:false,error:String(e?.message??e)});}
};

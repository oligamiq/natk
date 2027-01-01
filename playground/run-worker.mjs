import {executePure} from './wasm.mjs';
self.onmessage=async event=>{
  let RuntimeErrorType;
  try{
    const bytes=new Uint8Array(event.data.wasm);
    let result;
    if(event.data.runtimeMap){
      const {executeWebReported,NatkRuntimeError}=await import('./runtime-diagnostics.mjs');RuntimeErrorType=NatkRuntimeError;
      result=await executeWebReported(bytes,event.data.runtimeMap);
    }else result=await executePure(bytes);
    self.postMessage({ok:true,result});
  }catch(e){
    const runtimeDiagnostic=RuntimeErrorType&&e instanceof RuntimeErrorType?{reason:e.reason,siteId:e.siteId,source:e.source,start:e.start,end:e.end,mode:e.mode}:null;
    self.postMessage({ok:false,error:String(e?.message??e),runtimeDiagnostic});
  }
};

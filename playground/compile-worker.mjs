import {compileSource} from './compile.mjs';
self.onmessage=async event=>{
  try{
    const {compiler,source,modules}=event.data;
    const result=await compileSource(new Uint8Array(compiler),source,modules);
    self.postMessage({ok:true,result},result.wasm?[result.wasm.buffer]:[]);
  }catch(e){self.postMessage({ok:false,error:String(e?.message??e)});}
};

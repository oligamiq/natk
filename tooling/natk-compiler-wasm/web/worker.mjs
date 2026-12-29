// Caller-owned Worker: terminate() at the desired CPU/time budget. All
// compiler bytes are supplied by the caller, and only artifacts are returned.
import {createCompiler} from './compiler.mjs';
let busy=false;
self.onmessage=async event=>{
    const {id,compiler,request}=event.data||{};
    if(busy){self.postMessage({id,error:'compiler Worker busy'});return;}
    busy=true;
    try{
        const instance=await createCompiler(compiler);
        const result=instance.compile(request);
        self.postMessage({id,result},result.artifact?[result.artifact.buffer]:[]);
    }catch(error){
        self.postMessage({id,error:String(error?.message||error)});
    }finally{busy=false;}
};

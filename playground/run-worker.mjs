import {executePure} from './wasm.mjs';
self.onmessage=async event=>{
  try{
    const result=await executePure(new Uint8Array(event.data.wasm));
    self.postMessage({ok:true,result});
  }catch(e){self.postMessage({ok:false,error:String(e?.message??e)});}
};

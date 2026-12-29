// WABT's browser-compatible release, packaged from a pinned local dependency.
// A classic, fresh Worker isolates disassembly and its own WebAssembly runtime.
self.onmessage=async event=>{
  let parsed;
  try{
    const bytes=new Uint8Array(event.data.wasm);
    if(bytes.length>1048576||!WebAssembly.validate(bytes))throw Error('invalid or oversized Core Wasm');
    importScripts('./wabt.js');
    const wabt=await WabtModule();
    parsed=wabt.readWasm(bytes,{readDebugNames:true});
    const result=parsed.toText({foldExprs:false,inlineExport:false});
    if(result.length>2097152)throw Error('WAT display budget exceeded');
    self.postMessage({ok:true,result});
  }catch(e){self.postMessage({ok:false,error:String(e?.message??e)});}
  finally{parsed?.destroy();}
};

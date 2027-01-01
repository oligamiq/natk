// Framing is identical to tools/bundle_bootstrap.py, with explicit UI limits.
export const MAX_SOURCE_BYTES = 65536;
const encoder = new TextEncoder();
const decoder = new TextDecoder();
const pathPattern = /^[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*$/;
export function frame(root, modules = [], maxBytes = MAX_SOURCE_BYTES, rootMarker = '') {
  if (!['','@web-stack','@web-stack-dbg','@web-callback','@web-callback-dbg'].includes(rootMarker)) throw Error('invalid explicit Web root');
  if (!Array.isArray(modules) || modules.length > 64) throw Error('module count budget exceeded');
  if (!Number.isSafeInteger(maxBytes) || maxBytes < 1 || maxBytes > MAX_SOURCE_BYTES) throw Error('invalid source budget');
  const sorted = modules.map(({path, source})=>({path, source})).sort((a,b)=>a.path<b.path?-1:a.path>b.path?1:0);
  const names = new Set(), pieces=[], entries=[];
  let size=0;
  for (const {path, source} of [{path:rootMarker,source:root},...sorted]) {
    if (typeof path!=='string' || (entries.length && (!pathPattern.test(path)||path.length>128))) throw Error('invalid module path');
    if (names.has(path)) throw Error('duplicate module path');
    names.add(path);
    if (typeof source!=='string' || !source.isWellFormed()) throw Error('invalid UTF-16 source');
    if (source.length > maxBytes-size) throw Error('source budget exceeded');
    const body=encoder.encode(source);
    const header=encoder.encode(path+'\n'+body.length+'\n');
    const trailer=encoder.encode('\n@\n');
    const start=size+header.length, end=start+body.length;
    size=end+trailer.length;
    if(size>maxBytes) throw Error('source budget exceeded');
    entries.push({path:entries.length?path:'<entry>',start,end,headerStart:start-header.length,body});
    pieces.push(header,body,trailer);
  }
  const bytes=new Uint8Array(size);let pos=0;
  for(const piece of pieces){bytes.set(piece,pos);pos+=piece.length;}
  return {bytes,entries};
}
export function locate(bundle, offset) {
  if(!Number.isSafeInteger(offset))return null;
  for(const entry of bundle.entries){
    if(offset>=entry.start&&offset<=entry.end){
      const byteOffset=offset-entry.start;
      let line=1,lineStart=0;
      for(let i=0;i<byteOffset;i++)if(entry.body[i]===10){line++;lineStart=i+1;}
      return {path:entry.path,byteOffset,line,byteColumn:byteOffset-lineStart+1,
        characterColumn:decoder.decode(entry.body.subarray(lineStart,byteOffset)).length+1};
    }
    if(offset>=entry.headerStart&&offset<entry.start)return {path:entry.path,header:true,byteOffset:offset-entry.headerStart};
  }
  return null;
}
export function decodeStatus(raw,bundle){
  const status=BigInt.asUintN(64,raw);
  const code=Number(status&1023n),start=Number((status>>10n)&134217727n),end=Number(status>>37n);
  return {code,start,end,location:start||end?locate(bundle,start):null,endLocation:start||end?locate(bundle,end):null};
}
export const PROPERTIES = Object.freeze([
  'computation','branch','allocation','async_suspend','async_save','async_restore','async_state_transition','memory','memory_read','memory_write','dynamic_dispatch','guest_memory','guest_memory_growth','guest_alloc','guest_memory_read','guest_memory_write','guest_global_read','guest_global_write','call','overflow_check','bounds_check',
]);

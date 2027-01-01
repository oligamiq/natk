const u32=n=>{const out=[];do{const v=n%128;n=Math.floor(n/128);out.push(v|(n?128:0));}while(n);return out;};
export const name=s=>{const b=[...new TextEncoder().encode(s)];return [...u32(b.length),...b];};
export const section=(id,payload)=>[id,...u32(payload.length),...payload];
export const header=[0,97,115,109,1,0,0,0];
export const src='fn main()->u64{1+2}';
export const sources=[['<entry>',src]];

// Deliberately small original Wasm test modules. These are actual runtime
// fixtures, not evidence that the native compiler emits this profile yet.
export function fixture({mode='callback',reason=1,fail=true,extraCallback=false,wrongSignature=false}={}){
  const callback=mode==='callback';
  const types=callback?[
    2,0x60,1,wrongSignature?0x7e:0x7f,0,0x60,0,1,0x7e
  ]:[1,0x60,0,1,0x7e];
  const imports=callback?section(2,[1,...name('natk.runtime.diagnostics.v1'),...name('panic'),0,0]):[];
  const fn=callback?1:0;
  const prefix=[...header,...section(1,types),...imports,...section(3,[1,fn]),...section(7,[1,...name('_start'),0,fn])];
  const extra=extraCallback?[0x41,1,0x10,0]:[];
  const guard=[0x42,fail?1:0,0x42,reason===2?1:0,reason===2?0x5a:0x56,0x04,0x40];
  const call=callback?[wrongSignature?0x42:0x41,1,0x10,0]:[];
  const trapAt=1+extra.length+guard.length+call.length;
  const body=[0,...extra,...guard,...call,0,0x0b,0x42,42,0x0b];
  const pre=[1,...u32(body.length)];
  const code=[...pre,...body];
  const offset=prefix.length+1+u32(code.length).length+pre.length+trapAt;
  const wasm=Uint8Array.from([...prefix,...section(10,code)]);
  if(!WebAssembly.validate(wasm))throw Error("invalid test fixture Wasm");
  return {wasm,sites:[[1,fn,offset,reason,0,15,18]]};
}

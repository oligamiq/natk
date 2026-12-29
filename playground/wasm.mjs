import {LIMITS} from './host.mjs';
// Parse only bounded binary section/entry metadata to enforce pure capability
// policy. Browser's own validator separately verifies all instructions/types.
const disabled = new Map([[2,'import'],[4,'table'],[5,'memory'],[8,'start'],[9,'element'],[11,'data'],[12,'data-count'],[13,'tag']]);
const demand=(p,m)=>{if(!p)throw Error(m);};
function reader(bytes){
  let p=0;
  function byte(){demand(p<bytes.length,'truncated Wasm section');return bytes[p++];}
  function u32(){let n=0;for(let i=0;i<5;i++){const b=byte();if(i===4&&b>15)throw Error('invalid Wasm u32 LEB');n+=(b&127)*2**(7*i);if(!(b&128))return n;}throw Error('unterminated Wasm u32 LEB');}
  function take(n){demand(Number.isSafeInteger(n)&&n>=0&&p+n<=bytes.length,'truncated Wasm section');const s=bytes.subarray(p,p+n);p+=n;return s;}
  return {byte,u32,take,done:()=>p===bytes.length};
}
function policy(bytes) {
  demand(bytes instanceof Uint8Array&&bytes.length>=8&&bytes.length<=LIMITS.maxOutput,'Wasm output byte budget exceeded or invalid');
  const r=reader(bytes);
  demand([...r.take(8)].join(',')==='0,97,115,109,1,0,0,0','invalid Core Wasm header');
  let types=[],functions=[],entry=null,exportCount=0;
  while(!r.done()){
    const id=r.byte(),len=r.u32(),s=reader(r.take(len));
    if(disabled.has(id))throw Error('pure execution denies '+disabled.get(id)+' section');
    if(id===1){
      const n=s.u32();demand(n<=bytes.length,'invalid type count');
      for(let i=0;i<n;i++){
        demand(s.byte()===0x60,'unsupported non-function type');
        const pc=s.u32(),params=s.take(pc),rc=s.u32(),results=s.take(rc);
        demand(params.every(v=>v===0x7e||v===0x7f)&&results.every(v=>v===0x7e||v===0x7f),'unsupported non-integer type in pure profile');
        types.push({params,results});
      }demand(s.done(),'invalid type section');
    }else if(id===3){
      const n=s.u32();demand(n<=bytes.length,'invalid function count');
      for(let i=0;i<n;i++)functions.push(s.u32());demand(s.done(),'invalid function section');
    }else if(id===7){
      const n=s.u32();demand(n===1,'pure entry must have exactly one export');
      exportCount=n;
      const name=new TextDecoder('utf-8',{fatal:true}).decode(s.take(s.u32()));
      demand(name==='_start'&&s.byte()===0,'missing function entry _start');entry=s.u32();
      demand(s.done(),'invalid export section');
    }
  }
  demand(exportCount===1&&entry!==null,'missing _start entry export');
  const sig=types[functions[entry]];
  demand(sig&&sig.params.length===0&&sig.results.length<=1,'invalid pure _start entry signature');
  return sig;
}
export async function validatePure(bytes){
  const signature=policy(bytes);
  const module=await WebAssembly.compile(bytes);
  demand(WebAssembly.Module.imports(module).length===0,'pure execution denies imports');
  const exp=WebAssembly.Module.exports(module);
  demand(exp.length===1&&exp[0].name==='_start'&&exp[0].kind==='function','invalid entry export');
  return {module,signature};
}
export async function executePure(bytes){
  const {module,signature}=await validatePure(bytes);
  const instance=await WebAssembly.instantiate(module,{});
  const value=instance.exports._start();
  if(signature.results.length===0)return '()';
  if(typeof value==='bigint')return BigInt.asUintN(64,value).toString();
  return String(value);
}

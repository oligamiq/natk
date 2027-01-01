// Implements the caller's explicit host backing ABI from runtime/core-wasm/{input,storage}.rs.
// All resource handles are tokens, never pointers; cannot open a filesystem or network.
export const LIMITS=Object.freeze({words:1048576,maxOutput:1048576,maxDiagnosticWords:250000,maxBlocks:4096,maxHostCalls:10000000});
const OK=0n,ERR=1n,INPUT=1n,PROVIDER=2n,FAIL=1n;
const demand=(p,m)=>{if(!p)throw Error(m);};
export function createBacking(input, options={}) {
  demand(input instanceof Uint8Array && input.byteLength<=65536,'invalid input backing');
  const {runtimeReporting,...budgetOptions}=options;
  const rootEnd=input.indexOf(10);
  const root=rootEnd>=0&&rootEnd<=17?new TextDecoder().decode(input.subarray(0,rootEnd)):'';
  const authorizeRuntime=(runtimeReporting==='stack'&&(root==='@web-stack'||root==='@web-stack-dbg'))||(runtimeReporting==='callback'&&(root==='@web-callback'||root==='@web-callback-dbg'));
  demand(runtimeReporting===undefined||authorizeRuntime,'runtime reporting requires an explicit matching Web request');
  const limits={...LIMITS,...budgetOptions};
  for(const [name,ceiling] of Object.entries(LIMITS)){
    demand(Number.isSafeInteger(limits[name])&&limits[name]>=0&&limits[name]<=ceiling,'invalid '+name+' budget');
  }
  const blocks=new Map();
  let inputOpened=false,inputLive=false,providerOpened=false,providerLive=false,next=3n,reserved=0,output=null,diagnostics=null,runtimeReport=null,collected=false,calls=0;
  const checkInput=h=>demand(inputLive&&h===INPUT,'invalid or expired input owner');
  const checkProvider=p=>demand(providerLive&&p===PROVIDER,'invalid or expired provider');
  const block=h=>{const b=blocks.get(h);demand(b,'invalid or expired block');return b;};
  const index=(i,length)=>i>=0n&&i<BigInt(length)?Number(i):-1;
  const transfer=(h,b)=>{blocks.delete(h);return b;};
  const protect=functions=>Object.freeze(Object.fromEntries(Object.entries(functions).map(([name,fn])=>[name,(...args)=>{
    demand(!collected,'finished backing');
    demand(++calls<=limits.maxHostCalls,'host call budget exhausted');
    return fn(...args);
  }])));
  const imports=Object.freeze({
    'natk.input.v1':protect({
      input_open(){if(inputOpened)return [ERR,FAIL];inputOpened=true;inputLive=true;return [OK,INPUT];},
      input_len(h){checkInput(h);return [BigInt(input.length),h];},
      input_byte(h,i){checkInput(h);const n=index(i,input.length);demand(n>=0,'input offset out of bounds');return [BigInt(input[n]),h];},
      input_close(h){checkInput(h);inputLive=false;},
    }),
    'natk.storage.v1':protect({
      provider_open(){if(providerOpened)return [ERR,FAIL];providerOpened=true;providerLive=true;return [OK,PROVIDER];},
      block_alloc(p,n){
        checkProvider(p);
        if(n<0n||n>BigInt(limits.words-reserved)||blocks.size>=limits.maxBlocks)return [ERR,FAIL,p];
        const cap=Number(n);let arr;
        try{arr=new BigUint64Array(cap);}catch{return [ERR,FAIL,p];}
        const h=next++;blocks.set(h,{arr,len:0});reserved+=cap;return [OK,h,p];
      },
      block_len(h){return [BigInt(block(h).len),h];},
      block_get(h,i){const b=block(h),n=index(i,b.len);return n<0?[ERR,FAIL,h]:[OK,BigInt.asIntN(64,b.arr[n]),h];},
      block_push(h,v){const b=block(h);if(b.len>=b.arr.length)return [ERR,FAIL,h];b.arr[b.len++]=BigInt.asUintN(64,v);return [OK,OK,h];},
      block_set(h,i,v){const b=block(h),n=index(i,b.len);if(n<0)return [ERR,FAIL,h];b.arr[n]=BigInt.asUintN(64,v);return [OK,OK,h];},
      block_truncate(h,n){const b=block(h);if(n<0n||n>BigInt(b.len))return [ERR,FAIL,h];b.len=Number(n);return [OK,OK,h];},
      block_close(h){reserved-=block(h).arr.length;blocks.delete(h);},
      provider_close(p){
        checkProvider(p);if(blocks.size)return [ERR,p];
        demand(reserved===(output?.arr.length||0)+(diagnostics?.arr.length||0),'storage budget accounting invariant');
        reserved=0;providerLive=false;return [OK,OK];
      },
    }),
    'natk.output.v1':protect({
      block_publish(h){
        const b=block(h);if(output||b.len>limits.maxOutput||b.arr.subarray(0,b.len).some(w=>w>255n))return [ERR,h];
        output=transfer(h,b);return [OK,OK];
      },
    }),
    'natk.diag.v1':protect({
      block_report(h){
        const b=block(h);if(diagnostics||b.len>limits.maxDiagnosticWords||b.len%4)return [ERR,h];
        let previous=null;
        for(let i=0;i<b.len;i+=4){
          const p=b.arr[i],s=b.arr[i+1],a=b.arr[i+2],e=b.arr[i+3];
          if(p===0n){
            // Version 1, explicit stack or callback reporting. A sole header with count=0 is
            // meaningful and cannot be replaced by an absent sideband.
            if(!authorizeRuntime||s!==1n||a!==(runtimeReporting==='callback'?1n:0n)||e>BigInt(limits.maxDiagnosticWords/4|0)||BigInt(b.len-i-4)!==e*8n)return [ERR,h];
            const sites=[];let prevFn=-1n,prevOffset=-1n;
            for(let row=i+4;row<b.len;row+=8){
              const [tag,kind,fn,offset,id,reason,start,end]=b.arr.subarray(row,row+8);
              if(tag!==0n||kind!==2n||id!==BigInt(sites.length+1)||id>2147483647n||fn>4294967295n||offset>BigInt(limits.maxOutput)||fn<prevFn||offset<=prevOffset||!(reason===1n||reason===2n)||start>=end||end>BigInt(input.length))return [ERR,h];
              sites.push({id:Number(id),functionIndex:Number(fn),offset:Number(offset),reason:Number(reason),start:Number(start),end:Number(end)});
              prevFn=fn;prevOffset=offset;
            }
            runtimeReport={warningWords:i,sites};break;
          }
          if(!p||(p&(p-1n))!==0n||p>1048576n||!(s===106n||s===107n)||a>=e||e>BigInt(input.length))return [ERR,h];
          if(previous&&(a<previous[0]||(a===previous[0]&&(e<previous[1]||(e===previous[1]&&p<=previous[2])))))return [ERR,h];
          previous=[a,e,p];
        }
        if(authorizeRuntime&&!runtimeReport)return [ERR,h];
        diagnostics=transfer(h,b);return [OK,OK];
      },
    }),
  });
  function finish(){
    demand(!collected,'already collected backing');
    demand(!inputLive&&!providerLive&&!blocks.size&&!reserved,'backing not settled');
    collected=true;
    let wasm=null;const rows=[];
    if(output){wasm=new Uint8Array(output.len);for(let i=0;i<output.len;i++)wasm[i]=Number(output.arr[i]);}
    if(diagnostics)for(let i=0;i<(runtimeReport?.warningWords??diagnostics.len);i+=4){
      rows.push({property:Number(diagnostics.arr[i]),status:Number(diagnostics.arr[i+1]),start:Number(diagnostics.arr[i+2]),end:Number(diagnostics.arr[i+3])});
    }
    const result={wasm,diagnostics:rows};
    if(authorizeRuntime){result.runtimeReporting=runtimeReport?runtimeReporting:null;result.runtimeSites=runtimeReport?.sites??[];}
    output=null;diagnostics=null;runtimeReport=null;return result;
  }
  return {imports,finish};
}

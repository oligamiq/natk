import {COMPILER_REVISION,COMPILER_SIZE,WEB_REPORTING_SUPPORTED} from './compile.mjs';
import {attachSyntaxHighlight} from './syntax.mjs';
import {frame,locate} from './bundle.mjs';
const $=id=>document.getElementById(id);
const TIMEOUT=5000;
let current=null, artifact=null, runtimeMap=null, blobURL=null, mapURL=null, compilerBytes=null;
const source=$('source'),result=$('result'),diagnostics=$('diagnostics'),status=$('status'),download=$('download');
const refreshSource=attachSyntaxHighlight(source);
const examples={
  answer:{source:'fn main() -> u64 {\n    return 42;\n}'},
  arith:{source:'use arithmetic::square;\n\nfn main() -> u64 {\n    let mut n: u64 = 4;\n    while n < 8 { n = n + 1; }\n    return square(n) + 2;\n}',modules:[{path:'arithmetic',source:'pub fn square(n: u64) -> u64 {\n    return n * n;\n}'}]},
  borrow:{source:'#[noncopy] enum E { Owned(u64) }\n\nfn update(e: &mut E) { e.payload = e.payload + 1; }\nfn take(e: E) -> u64 { match e { E::Owned(v) => {return v;}, } }\n\nfn main() -> u64 {\n    let mut e: E = E::Owned(9);\n    update(&mut e);\n    return take(e);\n}'},
  warning:{source:'#[expect(computation)]\nfn main() -> u64 {\n    let mut x: u64 = 6;\n    return x * 7;\n}'},
  sieve:{source:'fn main() -> u64 {\n    let mut n: u64 = 0;\n    let mut sum: u64 = 0;\n    while n < 100 {\n        sum = sum + n;\n        n = n + 1;\n    }\n    return sum;\n}'},
};
function setState(state,text){status.dataset.state=state;status.textContent=text;}
function busy(b){$('run').disabled=b||!compilerBytes;$('compile').disabled=b||!compilerBytes;$('stop').disabled=!b;$('show-wat').disabled=b||!artifact;}
function clearArtifact(){
  if(blobURL)URL.revokeObjectURL(blobURL);
  if(mapURL)URL.revokeObjectURL(mapURL);
  blobURL=null;mapURL=null;artifact=null;runtimeMap=null;$('map-download-link').removeAttribute('href');$('map-download').disabled=true;$('download-link').removeAttribute('href');download.disabled=true;$('show-wat').disabled=true;$('wat').textContent='—';$('size').textContent='未生成';
}
function edit(){
  if(current){current.abort('cancelled');current=null;busy(false);}
  clearArtifact();result.textContent='';diagnostics.textContent='—';setState(compilerBytes?'ready':'loading',compilerBytes?'編集済み':'準備中…');
}
function addModule(path='',text=''){
  if($('modules').children.length>=64)return;
  const row=document.createElement('div');row.className='module';
  const heading=document.createElement('div');heading.className='module-controls';
  const name=document.createElement('input');name.className='module-name';name.placeholder='module::name';name.setAttribute('aria-label','モジュールパス');name.value=path;
  const remove=document.createElement('button');remove.type='button';remove.className='secondary';remove.textContent='削除';
  const area=document.createElement('textarea');area.className='module-source';area.rows=5;area.value=text;area.spellcheck=false;area.setAttribute('aria-label','モジュールソース');
  heading.append(name,remove);row.append(heading,area);$('modules').append(row);attachSyntaxHighlight(area);
  name.addEventListener('input',edit);area.addEventListener('input',edit);remove.addEventListener('click',()=>{row.remove();edit();});
}
function setExample(name){
  const e=examples[name];source.value=e.source;refreshSource();$('modules').replaceChildren();
  for(const module of e.modules||[])addModule(module.path,module.source);
  edit();
}
function snapshot(){
  return {source:source.value,modules:[...$('modules').children].map(row=>({path:row.querySelector('.module-name').value,source:row.querySelector('.module-source').value}))};
}
function location(loc){return loc?loc.path+':'+(loc.header?'header':loc.line+':'+loc.byteColumn)+' (byte '+loc.byteOffset+')':'span unavailable';}
function showArtifact(bytes,map){
  artifact=bytes;runtimeMap=map??null;
  if(runtimeMap){mapURL=URL.createObjectURL(new Blob([JSON.stringify(runtimeMap,null,2)+'\n'],{type:'application/json'}));$('map-download-link').href=mapURL;$('map-download').disabled=false;}
  blobURL=URL.createObjectURL(new Blob([artifact],{type:'application/wasm'}));$('download-link').href=blobURL;download.disabled=false;$('size').textContent=artifact.byteLength.toLocaleString()+' bytes';
}
function isolated(url,data,transfer,job,type='module'){
  return new Promise((resolve,reject)=>{
    if(job.signal.aborted){reject(Error(job.signal.reason));return;}
    let worker;
    try{worker=new Worker(new URL(url,import.meta.url),{type});}catch(e){reject(e);return;}
    let done=false;
    const finish=(error,response)=>{
      if(done)return;done=true;clearTimeout(timer);job.signal.removeEventListener('abort',aborted);
      worker.terminate();error?reject(error):resolve(response);
    };
    const aborted=()=>finish(Error(job.signal.reason));
    const timer=setTimeout(()=>finish(Error('timeout')),TIMEOUT);
    job.signal.addEventListener('abort',aborted,{once:true});
    worker.onmessage=e=>{if(e.data?.ok){finish(null,e.data.result);return;}const error=Error(e.data?.error||'worker error');error.runtimeDiagnostic=e.data?.runtimeDiagnostic??null;finish(error);};
    worker.onerror=()=>finish(Error('worker execution failed'));
    worker.onmessageerror=()=>finish(Error('worker message error'));
    try{worker.postMessage(data,transfer);}catch(e){finish(e);}
  });
}
async function start(run){
  if(current||!compilerBytes)return;
  const job=new AbortController();current=job;clearArtifact();result.textContent='';diagnostics.textContent='—';busy(true);
  try{
    setState('compiling','コンパイル中…');
    const compiler=compilerBytes.slice();
    const reporting=$('reporting').value;
    const output=await isolated('./compile-worker.mjs',{compiler,...snapshot(),reporting,embedDiagnosticMap:reporting!=='ordinary'&&$('embed-map').checked},[compiler.buffer],job);
    if(current!==job)return;
    if(output.status!==0n){
      const e=output.error;
      diagnostics.textContent='コンパイラ診断 code='+e.code+' / status='+output.status+'\n'+location(e.location)+' → '+location(e.endLocation);
      setState('error','コンパイル失敗: code '+e.code);return;
    }
    showArtifact(output.wasm,output.runtimeMap);
    if(output.diagnostics.length)diagnostics.textContent=output.diagnostics.map(d=>(d.baseline?'[baseline] ':'')+d.name+': '+(d.status===106?'retained':'unknown / unproven')+' — '+location(d.location)+' → '+location(d.endLocation)).join('\n');
    if(!run){setState('done','コンパイル完了');return;}
    setState('running','実行中…');
    const wasm=artifact.slice();
    const value=await isolated('./run-worker.mjs',{wasm,runtimeMap},[wasm.buffer],job);
    if(current!==job)return;
    result.textContent=value;setState('done','実行完了');
  }catch(e){
    if(current!==job)return;
    const reason=String(e?.message||e);
    if(e.runtimeDiagnostic){
      const d=e.runtimeDiagnostic,input=snapshot(),bundle=frame(input.source,input.modules);
      const entry=bundle.entries.find(entry=>entry.path===d.source);
      const range=entry?location(locate(bundle,entry.start+d.start))+' → '+location(locate(bundle,entry.start+d.end)):d.source+' bytes '+d.start+'–'+d.end;
      const line='実行時診断: '+d.reason+' / site '+d.siteId+'\n'+range;
      diagnostics.textContent=(diagnostics.textContent==='—'?'':diagnostics.textContent+'\n')+line;
      setState('error',reason);
    }
    else if(reason==='timeout')setState('timeout','時間制限 (timeout): Workerを停止しました');
    else if(reason==='cancelled')setState('cancelled','停止しました');
    else setState('error',reason);
  }finally{if(current===job){current=null;busy(false);}}
}
$('show-wat').addEventListener('click',async()=>{
  if(!artifact||current)return;
  const job=new AbortController();current=job;busy(true);$('wat').textContent='WAT生成中…';
  try{
    const wasm=artifact.slice();
    const wat=await isolated('./wat-worker.js',{wasm},[wasm.buffer],job,'classic');
    if(current===job)$('wat').textContent=wat;
  }catch(e){if(current===job)$('wat').textContent='WAT: '+String(e?.message||e);}
  finally{if(current===job){current=null;busy(false);}}
});
$('add-module').addEventListener('click',()=>{addModule();edit();});
source.addEventListener('input',edit);
$('example').addEventListener('change',e=>setExample(e.target.value));
$('reporting').addEventListener('change',()=>{$('embed-map').disabled=$('reporting').value==='ordinary';edit();});
$('embed-map').addEventListener('change',edit);
$('run').addEventListener('click',()=>start(true));$('compile').addEventListener('click',()=>start(false));
$('stop').addEventListener('click',()=>current?.abort('cancelled'));
download.addEventListener('click',()=>{if(blobURL)$('download-link').click();});
$('map-download').addEventListener('click',()=>{if(mapURL)$('map-download-link').click();});
window.addEventListener('pagehide',()=>{current?.abort('cancelled');if(blobURL)URL.revokeObjectURL(blobURL);if(mapURL)URL.revokeObjectURL(mapURL);});
if(!WEB_REPORTING_SUPPORTED){$('reporting').value='ordinary';for(const option of $('reporting').options)if(option.value!=='ordinary')option.disabled=true;$('embed-map').disabled=true;}
$('revision').textContent='Compiler: '+COMPILER_REVISION.slice(0,7)+' · '+COMPILER_SIZE.toLocaleString()+' bytes';
setExample('answer');
try{
  // Only this same-origin immutable compiler artifact is fetched by the UI.
  const response=await fetch('compiler.wasm',{cache:'no-store'});
  if(!response.ok)throw Error('compiler asset unavailable');
  const bytes=new Uint8Array(await response.arrayBuffer());
  if(bytes.length!==COMPILER_SIZE)throw Error('compiler artifact size mismatch');
  compilerBytes=bytes;setState('ready','準備完了');busy(false);
}catch(e){setState('error',String(e?.message||e));}

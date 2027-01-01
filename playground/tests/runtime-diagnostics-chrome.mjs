// Real Chrome smoke for the independent runtime helper and actual Wasm
// fixture code. This is not native compiler emission evidence.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import {createServer} from 'node:http';
import os from 'node:os';
import path from 'node:path';
import {spawn} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {fixture,sources} from './runtime-diagnostics-fixtures.mjs';

const directory=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
const actualDirectory=process.argv[2]?path.resolve(process.argv[2]):null;
const fixtures=actualDirectory
  ?await Promise.all(['overflow-callback','bounds-callback','overflow-stack'].map(async label=>{
    const mode=label.endsWith('-stack')?'stack':'callback';
    const wasm=await fs.readFile(path.join(actualDirectory,label+'.wasm'));
    const source=await fs.readFile(path.join(actualDirectory,label+'.nk'),'utf8');
    const rows=(await fs.readFile(path.join(actualDirectory,label+'.sites.tsv'),'utf8')).trim().split('\n');
    const sites=rows.map(line=>{
      const [id,fn,offset,reason,unit,start,end]=line.split('\t');
      assert.equal(unit,'<entry>');
      return [Number(id),Number(fn),Number(offset),Number(reason),0,Number(start),Number(end)];
    });
    return {wasm:[...wasm],mode,sites,sources:[['<entry>',source]]};
  }))
  :[
    {...fixture({mode:'callback'}),mode:'callback'},
    {...fixture({mode:'callback',reason:2}),mode:'callback'},
    {...fixture({mode:'stack'}),mode:'stack'},
  ].map(f=>({...f,wasm:[...f.wasm],sources}));
const html=`<!doctype html><meta charset="utf-8"><pre id="result">PENDING</pre>
<script type="module">
import {createRuntimeDiagnosticMap,executeWebReported,embedRuntimeDiagnosticMap,NatkRuntimeError} from '/runtime-diagnostics.mjs';
const data=${JSON.stringify(fixtures)};
try{
  const results=[];
  for(const fixture of data){
    const wasm=Uint8Array.from(fixture.wasm),sources=fixture.sources;
    const map=await createRuntimeDiagnosticMap(wasm,{mode:fixture.mode,sources,sites:fixture.sites});
    try{await executeWebReported(wasm,map,{sources});throw Error('expected actual trap');}
    catch(e){
      if(fixture.mode==='callback'&&!(e instanceof NatkRuntimeError))throw e;
      const reason=fixture.sites[0][3]===1?'overflow':'bounds';
      if(e instanceof NatkRuntimeError){
        if(e.reason!==reason||e.siteId!==1||e.source!=='<entry>'||e.start!==fixture.sites[0][5]||e.end!==fixture.sites[0][6])throw Error('mapped site mismatch');
        results.push(fixture.mode+':'+e.reason);
      }else{
        if(!(e instanceof WebAssembly.RuntimeError))throw e;
        results.push('stack:unmapped');
      }
    }
    if(fixture.mode==='callback'){
      const embedded=await embedRuntimeDiagnosticMap(wasm,map);
      try{await executeWebReported(embedded.wasm,undefined,{sources});throw Error('expected embedded trap');}
      catch(e){if(!(e instanceof NatkRuntimeError)||e.siteId!==1)throw e;}
    }
  }
  document.getElementById('result').textContent='PASS '+results.join(',');
}catch(e){document.getElementById('result').textContent='FAIL '+String(e?.stack??e);}
</script>`;
const allowed=new Set(['/runtime-diagnostics.mjs','/host.mjs','/bundle.mjs']);
const server=createServer(async(req,res)=>{
  if(req.url==='/'){res.writeHead(200,{'content-type':'text/html; charset=utf-8'});res.end(html);return;}
  if(!allowed.has(req.url)){res.writeHead(404);res.end();return;}
  try{
    const body=await fs.readFile(path.join(directory,req.url.slice(1)));
    res.writeHead(200,{'content-type':'text/javascript; charset=utf-8'});res.end(body);
  }catch{res.writeHead(500);res.end();}
});
let profile,chrome;
try{
  await new Promise((resolve,reject)=>{server.once('error',reject);server.listen(0,'127.0.0.1',resolve);});
  profile=await fs.mkdtemp(path.join(os.tmpdir(),'natk-web-diag-chrome.'));
  chrome=spawn(process.env.CHROME||'google-chrome',[
    '--headless=new','--disable-gpu','--disable-dev-shm-usage','--no-first-run','--no-default-browser-check',
    '--disable-background-networking','--disable-component-update','--disable-sync','--no-proxy-server',
    '--user-data-dir='+profile,'--dump-dom','--virtual-time-budget=10000',
    'http://127.0.0.1:'+server.address().port+'/'
  ],{stdio:['ignore','pipe','pipe']});
  let output='',stderr='';
  chrome.stdout.on('data',x=>output+=x);chrome.stderr.on('data',x=>stderr+=x);
  const status=await new Promise((resolve,reject)=>{
    const timeout=setTimeout(()=>{chrome.kill();reject(Error('Chrome runtime diagnostic test timed out'));},30000);
    chrome.on('error',e=>{clearTimeout(timeout);reject(e);});
    chrome.on('close',code=>{clearTimeout(timeout);resolve(code);});
  });
  assert.equal(status,0,stderr.slice(-2000));
  const result=output.match(/<pre id="result">([^<]*)<\/pre>/)?.[1];
  assert(result?.startsWith('PASS callback:overflow,callback:bounds,stack:'),result??output.slice(-1500));
  console.log(result);
}finally{
  chrome?.kill();
  await new Promise(resolve=>server.close(resolve));
  if(profile)await fs.rm(profile,{recursive:true,force:true});
}

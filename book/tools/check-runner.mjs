import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import {spawn} from 'node:child_process';
import {createServer} from 'node:http';
import {createHash} from 'node:crypto';

const input=path.resolve(process.argv[2]);
const temp=await fs.mkdtemp(path.join(os.tmpdir(),'natk-book-runner-test-'));
const staticRoot=path.join(temp,'book');
const wait=ms=>new Promise(r=>setTimeout(r,ms));
let chrome,server,ws;
async function until(fn,timeout=15000){const end=Date.now()+timeout;let last;while(Date.now()<end){try{const v=await fn();if(v)return v;}catch(e){last=e;}await wait(40);}throw Error('timeout waiting for condition: '+(last?.message||''));}
const hash=s=>createHash('sha256').update(s).digest('hex');
const escape=s=>s.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;');
const fixture={loop:'fn main()->u64{let mut n:u64=0;while n==0 {n=0;}return n;}\n',bad:'fn main()->u64{return false;}\n',import:'async fn main()->u64{return await test::pending_once(42);}\n',tampered:'fn main()->u64{return 42;}\n'};
try {
  await fs.cp(input,staticRoot,{recursive:true});
  const runnerVersions=await fs.readdir(path.join(staticRoot,'natk-runner'));assert.equal(runnerVersions.length,1);const revision=runnerVersions[0];
  const metadataPath=path.join(staticRoot,'natk-runner',revision,'examples.json');
  const metadata=JSON.parse(await fs.readFile(metadataPath,'utf8'));
  const names=Object.keys(metadata.examples);
  // Test-only fixtures are never included in the published archive.
  let blocks='';for(const [id,source] of Object.entries(fixture)){metadata.examples[id]={source_sha256:hash(source),expected:'',modules:[]};blocks+=`<pre><code class="language-nk" data-natk-run="${id}" data-natk-revision="${revision}" data-natk-sha256="${hash(source)}">${escape(id==='tampered'?source.replace('42','99'):source)}</code></pre>`;}
  const fixturePath=path.join(staticRoot,'getting-started.html');
  const page=await fs.readFile(fixturePath,'utf8');await fs.writeFile(fixturePath,page.replace('</main>',blocks+'</main>'));
  await fs.writeFile(metadataPath,JSON.stringify(metadata));
  const requests=[];let prefix='/',delayMetadata=false;
  server=createServer(async(req,res)=>{try {const p=new URL(req.url,'http://localhost').pathname;requests.push(p);if(!p.startsWith(prefix)){res.writeHead(404);res.end();return;}if(delayMetadata&&p.endsWith('/natk-runner/'+revision+'/examples.json'))await wait(250);let relative=decodeURIComponent(p.slice(prefix.length))||'index.html';if(relative.includes('..')||relative.startsWith('/'))throw Error('bad path');const f=path.join(staticRoot,relative);const ext=path.extname(f);const types={'.html':'text/html; charset=utf-8','.js':'application/javascript','.mjs':'application/javascript','.json':'application/json','.wasm':'application/wasm','.css':'text/css','.svg':'image/svg+xml','.woff2':'font/woff2','.png':'image/png'};const body=await fs.readFile(f);res.writeHead(200,{'Content-Type':types[ext]||'application/octet-stream','Cache-Control':'no-store'});res.end(body);}catch{if(!res.headersSent)res.writeHead(404);res.end();}});
  await new Promise(r=>server.listen(0,'127.0.0.1',r));const origin='http://127.0.0.1:'+server.address().port;
  const profile=path.join(temp,'chrome');chrome=spawn(process.env.CHROME||'google-chrome',['--headless=new','--disable-gpu','--disable-dev-shm-usage','--no-first-run','--no-default-browser-check','--disable-background-networking','--disable-component-update','--disable-sync','--no-proxy-server','--remote-debugging-port=0','--remote-debugging-address=127.0.0.1','--user-data-dir='+profile,'about:blank'],{stdio:['ignore','ignore','ignore']});
  const debugPort=await until(async()=>{if(chrome.exitCode!==null)throw Error('Chrome exited');return (await fs.readFile(path.join(profile,'DevToolsActivePort'),'utf8')).split('\n')[0];});
  const targets=await(await fetch(`http://127.0.0.1:${debugPort}/json/list`)).json();ws=new WebSocket(targets.find(p=>p.type==='page').webSocketDebuggerUrl);await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j;});
  let seq=0;const pending=new Map(),network=[],exceptions=[];ws.onmessage=event=>{const m=JSON.parse(event.data);if(m.method==='Network.requestWillBeSent')network.push(m.params.request.url);if(m.method==='Runtime.exceptionThrown')exceptions.push(m.params.exceptionDetails.text);const p=pending.get(m.id);if(p){pending.delete(m.id);m.error?p.reject(Error(JSON.stringify(m.error))):p.resolve(m.result);}};
  const cdp=(method,params={})=>new Promise((resolve,reject)=>{const id=++seq;pending.set(id,{resolve,reject});ws.send(JSON.stringify({id,method,params}));});
  const ev=async expression=>{const r=await cdp('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});if(r.exceptionDetails)throw Error(r.exceptionDetails.exception?.description||r.exceptionDetails.text);return r.result.value;};
  const selector=id=>`[data-natk-runner-for="${id}"]`;
  const act=(id,cls)=>ev(`document.querySelector(${JSON.stringify(selector(id)+' '+cls)}).click();true`);
  const state=id=>ev(`document.querySelector(${JSON.stringify(selector(id))})?.dataset.state`);
  const result=id=>ev(`document.querySelector(${JSON.stringify(selector(id)+' .natk-run-result')})?.textContent`);
  const waitState=(id,s,t)=>until(async()=>await state(id)===s,t);
  const navigate=async file=>{await cdp('Page.navigate',{url:origin+prefix+file});await until(()=>ev('document.readyState==="complete"&&location.pathname==='+JSON.stringify(prefix+file)));};
  await cdp('Runtime.enable');await cdp('Network.enable');await cdp('Page.enable');
  for(prefix of ['/', '/natk/']){
    requests.length=0;network.length=0;await navigate('getting-started.html');
    // RED if the real control isn't present, not a static mock result.
    assert(await ev('Boolean(document.querySelector(\'[data-natk-runner-for="return"] .natk-run-button\'))'),'missing actual Run button');
    assert(!requests.some(p=>p.includes('/natk-runner/')),'engine fetched without user click');
    assert(await ev('Boolean(document.querySelector("code[data-natk-run=return] span.hljs-keyword"))'),'syntax highlighting lost');
    assert(await ev('Boolean(document.querySelector("code[data-natk-run=return]").closest("pre").querySelector(".clip-button"))'),'mdBook copy control lost');
    delayMetadata=true;await act('return','.natk-run-button');await waitState('return','loading');await act('return','.natk-run-stop');await waitState('return','cancelled');delayMetadata=false;
    await act('return','.natk-run-button');await waitState('return','done');assert.equal(await result('return'),'42');
    await act('return','.natk-run-button');await waitState('return','done');assert.equal(await result('return'),'42');
    assert(requests.some(p=>p===prefix+'natk-runner/'+revision+'/compiler.wasm'),'actual compiler Wasm not fetched');
    await act('tampered','.natk-run-button');await waitState('tampered','error');assert.match(await result('tampered'),/source identity mismatch/);
    await act('bad','.natk-run-button');await waitState('bad','error');assert.match(await result('bad'),/301/);
    await act('import','.natk-run-button');await waitState('import','error');assert.match(await result('import'),/import/);
    await act('loop','.natk-run-button');await waitState('loop','running');assert(await ev(`document.querySelector(${JSON.stringify(selector('return')+' .natk-run-button')}).disabled`));await act('loop','.natk-run-stop');await waitState('loop','cancelled');
    await act('return','.natk-run-button');await waitState('return','done');assert.equal(await result('return'),'42');
    await act('loop','.natk-run-button');await waitState('loop','running');await waitState('loop','timeout',10000);await act('return','.natk-run-button');await waitState('return','done');assert.equal(await result('return'),'42');
    await navigate('values.html');assert.equal(await ev('document.querySelectorAll(".natk-run-button").length'),1);assert.equal(await ev('document.querySelectorAll(".natk-run-unavailable").length'),2);assert(await ev('Array.from(document.querySelectorAll(".natk-run-unavailable")).every(x=>x.textContent.includes("意図したエラー例"))'));
    await navigate('sugar.html');const methodCount=names.filter(id=>id.startsWith('method-')).length;assert.equal(await ev('document.querySelectorAll(".natk-run-button").length'),methodCount);
    if(methodCount===0)assert(await ev('Array.from(document.querySelectorAll(".natk-run-unavailable")).filter(x=>x.textContent.includes("CLIでは実行可")).length===2'));
    for(const file of ['regions.html','io.html']){await navigate(file);assert.equal(await ev('document.querySelectorAll(".natk-run-button").length'),0);assert(await ev('document.querySelectorAll(".natk-run-unavailable").length>0'));}
    await navigate('print.html');for(const id of names){assert(await ev(`Boolean(document.querySelector(${JSON.stringify(selector(id)+' .natk-run-button')}))`),'missing runnable '+id);await act(id,'.natk-run-button');await waitState(id,'done');assert.equal(await result(id),metadata.examples[id].expected,id);}
    await cdp('Emulation.setDeviceMetricsOverride',{width:390,height:844,deviceScaleFactor:1,mobile:true});assert(await ev('document.documentElement.scrollWidth<=innerWidth+1'));await cdp('Emulation.clearDeviceMetricsOverride');
    assert(network.every(x=>x.startsWith(origin+prefix)||x==='about:blank'||x.startsWith('data:')),'external or wrong mount request '+network);
    assert.deepEqual(exceptions,[]);console.log('PASS '+prefix+' actual '+names.length+' runnable values, lazy load, unsupported snippets, diagnostics, timeout/cancel/repeat, mobile, network');
  }
}finally{ws?.close();if(chrome&&chrome.exitCode===null){chrome.kill('SIGTERM');await Promise.race([new Promise(r=>chrome.once('exit',r)),wait(1500)]);if(chrome.exitCode===null)chrome.kill('SIGKILL');}if(server)await new Promise(r=>server.close(r));await fs.rm(temp,{recursive:true,force:true,maxRetries:10,retryDelay:100});}

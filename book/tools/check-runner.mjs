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
  let blocks='';for(const [id,source] of Object.entries(fixture)){metadata.examples[id]={source_sha256:hash(source),expected:'',modules:[],reporting:'callback'};blocks+=`<pre><code class="language-nk" data-natk-run="${id}" data-natk-revision="${revision}" data-natk-sha256="${hash(source)}" data-natk-reporting="callback">${escape(id==='tampered'?source.replace('42','99'):source)}</code></pre>`;}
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
  const change=async(id,source)=>{let a=selector(id)+' .natk-edit-source';await ev(`(()=>{const x=document.querySelector(${JSON.stringify(a)});x.focus();x.select();return true;})()`);await cdp('Input.insertText',{text:source});assert.equal(await ev(`document.querySelector(${JSON.stringify(a)}).value`),source);};
  const reporting=(id,mode)=>ev(`(()=>{const x=document.querySelector(${JSON.stringify(selector(id)+' .natk-run-reporting')});x.value=${JSON.stringify(mode)};x.dispatchEvent(new Event('change'));return x.value;})()`);
  const verifyDiagnostic=async(id,expected)=>{await act(id,'.natk-run-button');await waitState(id,'diagnostic');const text=await result(id);if(metadata.examples[id].mode==='runtime-diagnostic'){assert(text.includes(expected),id+': '+text);assert.match(text,/site [0-9]+.*callback/);assert.match(text,/<entry>:[0-9]+:[0-9]+ \(byte [0-9]+\)/);}else {assert(text.includes('code='+expected+' / status='),id+': '+text);assert(text.includes('<entry>:')||text.includes('span')||expected==='107',id+' missing actual span');}};
  const navigate=async file=>{await cdp('Page.navigate',{url:origin+prefix+file});await until(()=>ev('document.readyState==="complete"&&location.pathname==='+JSON.stringify(prefix+file)));};
  await cdp('Runtime.enable');await cdp('Network.enable');await cdp('Page.enable');
  for(prefix of ['/', '/natk/']){
    requests.length=0;network.length=0;await navigate('getting-started.html');
    // RED if the real control isn't present, not a static mock result.
    assert(await ev('Boolean(document.querySelector(\'[data-natk-runner-for="return"] .natk-run-button\'))'),'missing actual Run button');
    assert(await ev('document.querySelector(\'[data-natk-runner-for="return"] textarea\')?.getBoundingClientRect().height>0'),'missing initial visible textarea');
    assert.equal(await ev('document.querySelectorAll(".natk-edit-button").length'),0,'unnecessary edit toggle');
    assert.equal(await ev('document.querySelector("[data-natk-runner-for=return] .natk-run-reporting")?.value'),'callback','reliable reporting is the default before the first Run');
    assert.equal(await ev('document.querySelectorAll(".natk-diagnostic-button").length'),0,'unified Run retained');
    assert(!requests.some(p=>p.includes('/natk-runner/')),'engine fetched without user click');
    assert(await ev('Boolean(document.querySelector("[data-natk-runner-for=return] .natk-edit-layer span.hljs-keyword"))'),'initial syntax highlighting lost');
    assert(await ev('Boolean(document.querySelector("[data-natk-runner-for=return] .natk-copy-button"))'),'copy control lost');
    await change('return','// <img src=x onerror=alert(1)>\nfn main()->u64{return 73;}');await waitState('return','edited');assert(await ev('document.activeElement===document.querySelector("[data-natk-runner-for=return] textarea")'));assert(await ev('document.querySelector("[data-natk-runner-for=return] .natk-edit-layer .hljs-number").textContent==="73"&&Boolean(document.querySelector("[data-natk-runner-for=return] .natk-edit-layer .hljs-comment"))'));assert.equal(await result('return'),'');assert.equal(await ev('document.querySelector("[data-natk-runner-for=return]").querySelectorAll("img").length'),0);
    await cdp('Browser.grantPermissions',{origin,permissions:['clipboardReadWrite','clipboardSanitizedWrite']});
    await act('return','.natk-copy-button');await until(()=>ev('document.querySelector("[data-natk-runner-for=return] .natk-copy-button").textContent==="コピー済み"'));
    assert.equal(await ev('navigator.clipboard.readText()'),'// <img src=x onerror=alert(1)>\nfn main()->u64{return 73;}');
    assert(await ev('(()=>{const p=document.querySelector("[data-natk-runner-for=return]"),a=p.querySelector("textarea"),m=p.querySelector(".natk-edit-layer"),c=m.querySelector(".hljs-number");const x=getComputedStyle(a),y=getComputedStyle(m);return x.fontFamily===y.fontFamily&&x.fontSize===y.fontSize&&x.lineHeight===y.lineHeight&&x.padding===y.padding&&x.color==="rgba(0, 0, 0, 0)"&&getComputedStyle(c).color!==x.color&&y.visibility==="visible";})()'));
        assert(!requests.some(p=>p.includes('/natk-runner/')),'direct edit fetched assets before Run');
    delayMetadata=true;await act('return','.natk-run-button');await waitState('return','loading');await act('return','.natk-run-stop');await waitState('return','cancelled');delayMetadata=false;
    await act('return','.natk-run-button');await waitState('return','done');assert.equal(await result('return'),'73');
    // A real overflow and UTF-8-containing bounds trap are mapped by the
    // actual callback worker. Changing the reporting option is explicit.
    await change('return','fn main()->u64{let n:u64=18446744073709551615; return n+1;}');await act('return','.natk-run-button');await waitState('return','diagnostic');assert.match(await result('return'),/overflow.*site 1.*callback/);assert.match(await result('return'),/<entry>:1:55 \(byte 54\) → <entry>:1:58 \(byte 57\)/);
    const boundSource='// 竹\nfn at(s:str16,i:u64)->u64{s[i]}fn forward(s:str16,i:u64)->u64{return at(s,i);}fn main()->u64{return forward("竹",3);}';
    await change('return',boundSource);await act('return','.natk-run-button');await waitState('return','diagnostic');assert.match(await result('return'),/bounds.*site 1.*callback/);assert.match(await result('return'),/<entry>:2:27 \(byte 33\) → <entry>:2:31 \(byte 37\)/);
    await reporting('return','stack');await act('return','.natk-run-button');await waitState('return','diagnostic');assert.match(await result('return'),/bounds.*site 1.*stack/);
    await reporting('return','ordinary');await act('return','.natk-run-button');await waitState('return','diagnostic');assert.match(await result('return'),/unreachable/);assert(!/<entry>/.test(await result('return')),'ordinary must not invent source location');
    await act('return','.natk-reset-button');assert.equal(await ev('document.querySelector("[data-natk-runner-for=return] .natk-run-reporting").value'),'callback');await act('return','.natk-run-button');await waitState('return','done');assert.equal(await result('return'),'42');

    await change('return','fn main()->u64{ let x = "abc"; return'); // deliberately incomplete
    assert(await ev('Boolean(document.querySelector("[data-natk-runner-for=return] .natk-edit-layer .hljs-string"))&&document.activeElement===document.querySelector("[data-natk-runner-for=return] textarea")'));
    await ev('document.querySelector("[data-natk-runner-for=return] textarea").dispatchEvent(new CompositionEvent("compositionstart"))');
    assert(await ev('!document.querySelector("[data-natk-runner-for=return] .natk-edit-wrapper").classList.contains("natk-highlight-active")'));
    await ev('document.querySelector("[data-natk-runner-for=return] textarea").dispatchEvent(new CompositionEvent("compositionend"))');
    assert(await ev('document.querySelector("[data-natk-runner-for=return] .natk-edit-wrapper").classList.contains("natk-highlight-active")'));
    await cdp('Emulation.setEmulatedMedia',{features:[{name:'forced-colors',value:'active'}]});assert(await ev('getComputedStyle(document.querySelector("[data-natk-runner-for=return] .natk-edit-layer")).visibility==="hidden"&&getComputedStyle(document.querySelector("[data-natk-runner-for=return] textarea")).color!=="rgba(0, 0, 0, 0)"'));await cdp('Emulation.setEmulatedMedia',{features:[]});
    await act('return','.natk-run-button');await waitState('return','diagnostic');assert.match(await result('return'),/code=112/);
    await change('return','fn main()->u64{return false;}');assert.equal(await result('return'),'');await act('return','.natk-run-button');await waitState('return','diagnostic');assert.match(await result('return'),/301/);
    await change('return',fixture.loop);await act('return','.natk-run-button');await waitState('return','running');await act('return','.natk-run-stop');await waitState('return','cancelled');
    await act('return','.natk-run-button');await waitState('return','running');await change('return','fn main()->u64{return 19;}');await waitState('return','edited');assert.equal(await result('return'),'');await act('return','.natk-run-button');await waitState('return','done');assert.equal(await result('return'),'19');
    await change('return',fixture.loop);await act('return','.natk-run-button');await waitState('return','running');await act('return','.natk-reset-button');await waitState('return','ready');assert.equal(await result('return'),'');assert(await ev('document.querySelector("[data-natk-runner-for=return] textarea").getBoundingClientRect().height>0'));assert(await ev('Boolean(document.querySelector("[data-natk-runner-for=return] .natk-edit-layer span.hljs-keyword"))'));assert(await ev('Boolean(document.querySelector("[data-natk-runner-for=return] .natk-copy-button"))'));
    await act('return','.natk-run-button');await waitState('return','done');assert.equal(await result('return'),'42');
    await act('return','.natk-run-button');await waitState('return','done');assert.equal(await result('return'),'42');
    assert(requests.some(p=>p===prefix+'natk-runner/'+revision+'/compiler.wasm'),'actual compiler Wasm not fetched');
    await act('tampered','.natk-run-button');await waitState('tampered','error');assert.match(await result('tampered'),/source identity mismatch/);
    await ev('document.querySelector("code[data-natk-run=return]").textContent="fn main()->u64{return 999;}"');await act('return','.natk-run-button');await waitState('return','error');assert.match(await result('return'),/source identity mismatch/);
    await ev('document.querySelector("code[data-natk-run=return]").textContent=document.querySelector("[data-natk-runner-for=return] textarea").value');
    await act('return','.natk-run-button');await waitState('return','done');assert.equal(await result('return'),'42');
    await act('bad','.natk-run-button');await waitState('bad','diagnostic');assert.match(await result('bad'),/301/);
    await act('import','.natk-run-button');await waitState('import','diagnostic');assert.match(await result('import'),/code=107/);await reporting('import','ordinary');await act('import','.natk-run-button');await waitState('import','diagnostic');assert.match(await result('import'),/import/);
    await act('loop','.natk-run-button');await waitState('loop','running');assert(await ev(`document.querySelector(${JSON.stringify(selector('return')+' .natk-run-button')}).disabled`));await act('loop','.natk-run-stop');await waitState('loop','cancelled');
    await act('return','.natk-run-button');await waitState('return','done');assert.equal(await result('return'),'42');
    await act('loop','.natk-run-button');await waitState('loop','running');await waitState('loop','timeout',10000);await act('return','.natk-run-button');await waitState('return','done');assert.equal(await result('return'),'42');
    await navigate('values.html');assert.equal(await ev('document.querySelectorAll(".natk-run-button").length'),3);assert.equal(await ev('document.querySelectorAll(".natk-diagnostic-button").length'),0);assert.equal(await ev('document.querySelectorAll(".natk-run-unavailable").length'),0);
    await verifyDiagnostic('negative-type','301');await change('negative-type','fn main()->u64{return 73;}');await act('negative-type','.natk-run-button');await waitState('negative-type','done');assert.equal(await result('negative-type'),'73');await act('negative-type','.natk-reset-button');await waitState('negative-type','ready');assert.equal(await result('negative-type'),'');await verifyDiagnostic('negative-type','301');
    await verifyDiagnostic('negative-overflow','overflow');await change('negative-overflow','fn main()->u64{return 73;}');await act('negative-overflow','.natk-run-button');await waitState('negative-overflow','done');assert.equal(await result('negative-overflow'),'73');await act('negative-overflow','.natk-reset-button');await verifyDiagnostic('negative-overflow','overflow');
    await navigate('data-types.html');
    assert.equal(await ev('document.querySelectorAll(".natk-run-button").length'),9);
    assert(await ev('(()=>{const p=document.querySelector("[data-natk-runner-for=trait-concrete]");const t=[...p.querySelectorAll(".natk-edit-layer .hljs-keyword")].map(x=>x.textContent);return ["trait","impl","for"].every(x=>t.includes(x));})()'),'trait syntax highlighting missing');
    await act('trait-concrete','.natk-run-button');await waitState('trait-concrete','done');assert.equal(await result('trait-concrete'),'42');
    await verifyDiagnostic('trait-missing','117');await verifyDiagnostic('trait-ambiguous','152');
    const traitOriginal=await ev('document.querySelector("[data-natk-runner-for=trait-concrete] textarea").value');
    await change('trait-missing',traitOriginal);await act('trait-missing','.natk-run-button');await waitState('trait-missing','done');assert.equal(await result('trait-missing'),'42');await act('trait-missing','.natk-reset-button');await verifyDiagnostic('trait-missing','117');
    await act('trait-bounded','.natk-run-button');await waitState('trait-bounded','done');assert.equal(await result('trait-bounded'),'42');await verifyDiagnostic('trait-bound-missing','152');
    assert(await ev('(()=>{const p=document.querySelector("[data-natk-runner-for=trait-where]");return [...p.querySelectorAll(".natk-edit-layer .hljs-keyword")].some(x=>x.textContent==="where");})()'),'where clause not highlighted');
    await act('trait-where','.natk-run-button');await waitState('trait-where','done');assert.equal(await result('trait-where'),'42');
    await change('trait-where','fn where(x:u64)->u64{return x;}fn main()->u64{return where(42);}');
    assert(await ev('(()=>{const p=document.querySelector("[data-natk-runner-for=trait-where]");return ![...p.querySelectorAll(".natk-edit-layer .hljs-keyword")].some(x=>x.textContent==="where");})()'),'ordinary identifier where incorrectly highlighted');
    await act('trait-where','.natk-run-button');await waitState('trait-where','done');assert.equal(await result('trait-where'),'42');await act('trait-where','.natk-reset-button');await act('trait-where','.natk-run-button');await waitState('trait-where','done');assert.equal(await result('trait-where'),'42');
    const assocOriginal=await ev('document.querySelector("[data-natk-runner-for=trait-associated] textarea").value');
    assert(await ev('(()=>{const p=document.querySelector("[data-natk-runner-for=trait-associated]");return [...p.querySelectorAll(".natk-edit-layer .hljs-keyword")].filter(x=>x.textContent==="type").length===3;})()'),'associated type declaration/definition highlighting missing');
    await act('trait-associated','.natk-run-button');await waitState('trait-associated','done');assert.equal(await result('trait-associated'),'42');
    const wrongAssoc=assocOriginal.replace('type Item = u64;','type Item = bool;');assert.notEqual(wrongAssoc,assocOriginal);
    await change('trait-associated',wrongAssoc);await act('trait-associated','.natk-run-button');await waitState('trait-associated','diagnostic');assert.match(await result('trait-associated'),/code=117/);
    await change('trait-associated','fn type(x:u64)->u64{return x;}fn main()->u64{return type(42);}');
    assert(await ev('(()=>{const p=document.querySelector("[data-natk-runner-for=trait-associated]");return ![...p.querySelectorAll(".natk-edit-layer .hljs-keyword")].some(x=>x.textContent==="type");})()'),'ordinary identifier type incorrectly highlighted');
    await act('trait-associated','.natk-run-button');await waitState('trait-associated','done');assert.equal(await result('trait-associated'),'42');
    await act('trait-associated','.natk-reset-button');assert.equal(await ev('document.querySelector("[data-natk-runner-for=trait-associated] textarea").value'),assocOriginal);
    await act('trait-associated','.natk-run-button');await waitState('trait-associated','done');assert.equal(await result('trait-associated'),'42');
    await navigate('modules.html');
    await change('module','use tutorial::math::square; fn main()->u64{return square(18446744073709551615);}');await act('module','.natk-run-button');await waitState('module','diagnostic');
    assert.match(await result('module'),/overflow.*site 1.*callback/);assert.match(await result('module'),/tutorial::math:2:12 \(byte 42\) → tutorial::math:2:17 \(byte 47\)/);assert.match(await result('module'),/n \* n/);
    await act('module','.natk-reset-button');await act('module','.natk-run-button');await waitState('module','done');assert.equal(await result('module'),'36');
    await navigate('sugar.html');const methodCount=names.filter(id=>id.startsWith('method-')).length;assert.equal(await ev('document.querySelectorAll(".natk-run-button").length'),methodCount);
    await navigate('regions.html');assert.equal(await ev('document.querySelectorAll(".natk-run-button").length'),names.filter(id=>id.startsWith('region-')).length);assert.equal(await ev('document.querySelectorAll(".natk-diagnostic-button").length'),0);await verifyDiagnostic('region-owner-repack','119');
    await navigate('io.html');assert.equal(await ev('document.querySelectorAll(".natk-run-button,.natk-diagnostic-button,.natk-edit-source").length'),0);assert(await ev('document.querySelectorAll(".natk-run-unavailable").length>0'));
    await navigate('print.html');
    for(const [id,mode] of [['sieve_annotated','stack'],['explicit_error','ordinary'],['negative-require','ordinary']]){
      assert.equal(await ev(`document.querySelector(${JSON.stringify(selector(id)+' .natk-run-reporting')}).value`),mode,id+' preset');await reporting(id,'callback');await act(id,'.natk-run-button');await waitState(id,'diagnostic');assert.match(await result(id),/code=107/);assert.equal(await ev(`document.querySelector(${JSON.stringify(selector(id)+' .natk-run-reporting')}).value`),'callback','no fallback');await act(id,'.natk-reset-button');assert.equal(await ev(`document.querySelector(${JSON.stringify(selector(id)+' .natk-run-reporting')}).value`),mode);
    }
    assert.equal(await ev('document.querySelectorAll(".natk-run-button").length'),names.length);assert.equal(await ev('document.querySelectorAll(".natk-diagnostic-button,.natk-edit-button").length'),0);for(const id of names){const row=metadata.examples[id];if((row.mode||'run')==='run'){assert(await ev(`Boolean(document.querySelector(${JSON.stringify(selector(id)+' .natk-run-button')}))`),'missing runnable '+id);await act(id,'.natk-run-button');await waitState(id,'done');assert.equal(await result(id),row.expected,id);}else await verifyDiagnostic(id,row.expected);}
    await cdp('Emulation.setDeviceMetricsOverride',{width:390,height:844,deviceScaleFactor:1,mobile:true});assert(await ev('document.documentElement.scrollWidth<=innerWidth+1'));assert(await ev('document.documentElement.scrollWidth<=innerWidth+1&&document.querySelector("[data-natk-runner-for=return] textarea").getBoundingClientRect().width<=innerWidth'));await act('return','.natk-reset-button');await cdp('Emulation.clearDeviceMetricsOverride');
    assert(network.every(x=>x.startsWith(origin+prefix)||x==='about:blank'||x.startsWith('data:')),'external or wrong mount request '+network);
    assert.deepEqual(exceptions,[]);console.log('PASS '+prefix+' actual '+names.filter(id=>metadata.examples[id].mode==='run').length+' values and '+names.filter(id=>metadata.examples[id].mode!=='run').length+' diagnostics, edit/reset, lazy load, unsupported snippets, timeout/cancel/repeat, mobile, network');
  }
}finally{ws?.close();if(chrome&&chrome.exitCode===null){chrome.kill('SIGTERM');await Promise.race([new Promise(r=>chrome.once('exit',r)),wait(1500)]);if(chrome.exitCode===null)chrome.kill('SIGKILL');}if(server)await new Promise(r=>server.close(r));await fs.rm(temp,{recursive:true,force:true,maxRetries:10,retryDelay:100});}

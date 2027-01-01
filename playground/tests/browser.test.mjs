// Real Chrome, isolated profile, local static serving only. No third-party driver.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {spawn} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {createHash} from 'node:crypto';
const dir=path.dirname(fileURLToPath(import.meta.url));
const dist=path.resolve(process.argv[2]||path.join(dir,'../dist'));
let proof=null;
try{proof=JSON.parse(await fs.readFile(path.join(dist,'compiler-proof.json'),'utf8'));}catch(e){if(e.code!=='ENOENT')throw e;}
const wait=(ms)=>new Promise(r=>setTimeout(r,ms));
let server,chrome,ws,profile;
async function until(fn,timeout=10000){
 const end=Date.now()+timeout;let last;
 while(Date.now()<end){try{const v=await fn();if(v)return v;}catch(e){last=e;}await wait(40);}
 throw Error('timeout waiting for condition'+(last?': '+last.message:''));
}
try{
 await fs.access(path.join(dist,'index.html'));
 profile=await fs.mkdtemp(path.join(os.tmpdir(),'natk-browser-'));
 server=spawn('python3',[path.join(dir,'../serve.py'),'--root',dist,'--port','0'],{stdio:['ignore','pipe','pipe']});
 let serverOutput='';server.stdout.on('data',x=>serverOutput+=x);
 server.stderr.on('data',x=>process.stderr.write(x));
 const port=await until(()=>{const x=serverOutput.match(/PORT=(\d+)/);return x&&x[1];});
 const url='http://127.0.0.1:'+port+'/';
 chrome=spawn(process.env.CHROME||'google-chrome',[
  '--headless=new','--disable-gpu','--disable-dev-shm-usage','--no-first-run','--no-default-browser-check',
  '--disable-background-networking','--disable-component-update','--disable-sync','--no-proxy-server',
  '--remote-debugging-port=0','--remote-debugging-address=127.0.0.1','--user-data-dir='+profile,'about:blank',
 ],{stdio:['ignore','ignore','pipe']});
 let chromeErr=''; chrome.stderr.on('data',x=>chromeErr+=x);
 const debugPort=await until(async()=>{if(chrome.exitCode!==null)throw Error('Chrome exited '+chrome.exitCode+' '+chromeErr.slice(-1500));return (await fs.readFile(path.join(profile,'DevToolsActivePort'),'utf8')).split('\n')[0];});
 const pages=await (await fetch('http://127.0.0.1:'+debugPort+'/json/list')).json();
 const page=pages.find(p=>p.type==='page');assert(page,'no page');
 ws=new WebSocket(page.webSocketDebuggerUrl);
 await new Promise((resolve,reject)=>{ws.onopen=resolve;ws.onerror=reject;});
 let seq=0;const pending=new Map(),network=[],exceptions=[];
 ws.onmessage=ev=>{
  const m=JSON.parse(ev.data);
  if(m.method==='Network.requestWillBeSent')network.push(m.params.request.url);
  if(m.method==='Runtime.exceptionThrown')exceptions.push(m.params.exceptionDetails.text);
  const p=pending.get(m.id);if(p){pending.delete(m.id);m.error?p.reject(Error(JSON.stringify(m.error))):p.resolve(m.result);}
 };
 const cdp=(method,params={})=>new Promise((resolve,reject)=>{const id=++seq;pending.set(id,{resolve,reject});ws.send(JSON.stringify({id,method,params}));});
 const ev=async expression=>{
  const r=await cdp('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});
  if(r.exceptionDetails)throw Error(r.exceptionDetails.exception?.description||r.exceptionDetails.text);
  return r.result.value;
 };
 const type=async source=>ev('document.querySelector("#source").value='+JSON.stringify(source)+';document.querySelector("#source").dispatchEvent(new Event("input"));true');
 const click=id=>ev('document.getElementById('+JSON.stringify(id)+').click();true');
 const state=()=>ev('document.querySelector("#status")?.dataset.state');
 const status=()=>ev('document.querySelector("#status").textContent');
 const output=()=>ev('document.querySelector("#result").textContent');
 const waitState=(s,t=10000)=>until(async()=>await state()===s,t);
 await cdp('Runtime.enable');await cdp('Network.enable');await cdp('Page.enable');
 await cdp('Page.navigate',{url});
 await until(()=>ev('Boolean(document.querySelector("#run")&&!document.querySelector("#run").disabled)'));

 // The editing surface remains a native textarea; the visual layer is decorative.
 const colored=String.raw`// fn <img src=x onerror=alert(1)>
fn main() -> u64 {
    let mut 日本: u64 = 0x2A;
    let message = "return \"text\"";
    // while false
    return 日本;
}`;
 await type(colored);
 const sourceLayer=await ev('document.querySelector("#source").parentElement.querySelector(".syntax-code")?.textContent');
 assert.equal(sourceLayer,colored,'exact source text is visible in a syntax layer');
 const syntaxTokens=await ev('Array.from(document.querySelector("#source").parentElement.querySelectorAll(".syntax-code span"),s=>[s.className,s.textContent,getComputedStyle(s).color])');
 const hasToken=(kind,token)=>syntaxTokens.some(([className,text])=>className==='token-'+kind&&text===token);
 assert(hasToken('keyword','fn'));assert(hasToken('type','u64'));assert(hasToken('number','0x2A'));
 assert(hasToken('string','"return \\"text\\""'));assert(hasToken('comment','// while false'));
 assert(hasToken('comment','// fn <img src=x onerror=alert(1)>'));
 assert.equal(await ev('document.querySelector("#source").parentElement.querySelectorAll("img").length'),0);
 const tokenColor=kind=>syntaxTokens.find(([name])=>name==='token-'+kind)[2];
 assert.notEqual(tokenColor('keyword'),tokenColor('number'),'keywords have visibly distinct color');
 assert.notEqual(tokenColor('string'),tokenColor('comment'));
 assert.equal(await ev('getComputedStyle(document.querySelector("#source")).color'),'rgba(0, 0, 0, 0)');
 assert.equal(await ev('document.querySelector("#source").parentElement.querySelector(".syntax-layer").getAttribute("aria-hidden")'),'true');

 // Native caret and selection remain operative; CDP inserts through the real editor.
 await ev('(()=>{const a=document.querySelector("#source");a.focus();a.setSelectionRange(0,0);return true;})()');
 await cdp('Input.insertText',{text:'// カーソル\n'});
 assert.equal(await ev('document.querySelector("#source").value'),'// カーソル\n'+colored);
 assert.equal(await ev('document.querySelector("#source").selectionStart'),'// カーソル\n'.length);
 assert.equal(await ev('document.querySelector("#source").parentElement.querySelector(".syntax-code").textContent'),'// カーソル\n'+colored);

 // Edits, programmatically selected examples, and module text all refresh.
 await ev('const e=document.querySelector("#example");e.value="arith";e.dispatchEvent(new Event("change"));true');
 assert(await ev('document.querySelector("#source").parentElement.querySelector(".syntax-code").textContent.includes("use arithmetic::square")'));
 assert.equal(await ev('document.querySelector(".module-source").parentElement.querySelector(".syntax-code").textContent'), 'pub fn square(n: u64) -> u64 {\n    return n * n;\n}');
 await ev('(()=>{const a=document.querySelector(".module-source");a.focus();a.setSelectionRange(0,0);return true;})()');
 await cdp('Input.insertText',{text:'// module\n'});
 assert(await ev('document.querySelector(".module-source").parentElement.querySelector(".syntax-code").textContent.startsWith("// module\\n")'));
 await ev('document.querySelector("#example").value="answer";document.querySelector("#example").dispatchEvent(new Event("change"));true');

 // Both scroll axes are synchronized under long lines and many lines.
 await type(('let x = 42; '+'α'.repeat(200)+'\n').repeat(40));
 await ev('(()=>{const a=document.querySelector("#source");a.scrollTop=140;a.scrollLeft=100;a.dispatchEvent(new Event("scroll"));return true;})()');
 assert(await ev('(()=>{const a=document.querySelector("#source"),p=a.parentElement.querySelector(".syntax-layer");return a.scrollTop>0&&a.scrollLeft>0&&a.scrollTop===p.scrollTop&&a.scrollLeft===p.scrollLeft;})()'));
 // During IME composition (and forced colors), the native text stays visible.
 await ev('document.querySelector("#source").dispatchEvent(new CompositionEvent("compositionstart"));true');
 assert.notEqual(await ev('getComputedStyle(document.querySelector("#source")).color'),'rgba(0, 0, 0, 0)');
 await ev('document.querySelector("#source").dispatchEvent(new CompositionEvent("compositionend"));true');
 assert.equal(await ev('getComputedStyle(document.querySelector("#source")).color'),'rgba(0, 0, 0, 0)');
 await cdp('Emulation.setEmulatedMedia',{features:[{name:'forced-colors',value:'active'}]});
 assert.notEqual(await ev('getComputedStyle(document.querySelector("#source")).color'),'rgba(0, 0, 0, 0)');
 await cdp('Emulation.setEmulatedMedia',{features:[]});
 await type('x'.repeat(65537));
 assert.equal(await ev('document.querySelector("#source").value.length'),65537);
 assert.notEqual(await ev('getComputedStyle(document.querySelector("#source")).color'),'rgba(0, 0, 0, 0)');
 await type('fn main()->u64{return 42;}');
 assert.equal(await ev('getComputedStyle(document.querySelector("#source")).color'),'rgba(0, 0, 0, 0)');
 console.log('Chrome actual syntax colors, safe text, module/sample edits, caret, scroll, IME and high-contrast fallback');
 await type('fn main()->u64{return 42;}');await click('run');await waitState('done');
 assert.equal(await output(),'42');assert.equal(await ev('document.querySelector("#download").disabled'),false);
 console.log('Chrome actual compile/run default result 42, download enabled');
 // The real verified package defaults to the explicit reliable Web route.
 // Legacy pinned packages retain ordinary-only mode rather than falling back.
 const reporting=await ev('document.querySelector("#reporting").value');
 if(reporting==='callback'){
  assert.equal(await ev('document.querySelector("#map-download").disabled'),false);
  const overflow='fn add(a:u64,b:u64)->u64{a+b}fn main()->u64{return add(18446744073709551615,1);}';
  const select=mode=>ev('document.querySelector("#reporting").value='+JSON.stringify(mode)+';document.querySelector("#reporting").dispatchEvent(new Event("change"));true');
  const getArtifact=async()=>Buffer.from(await ev('(async()=>Array.from(new Uint8Array(await (await fetch(document.querySelector("#download-link").href)).arrayBuffer())))()'));
  const getMap=()=>ev('(async()=>await (await fetch(document.querySelector("#map-download-link").href)).json())()');
  await type(overflow);await click('run');await waitState('error');
  assert.match(await ev('document.querySelector("#diagnostics").textContent'),/overflow.*site 1/);
  const cb=await getArtifact(),map=await getMap();
  assert.equal(map.mode,'callback');
  assert.equal(map.artifact_sha256,createHash('sha256').update(cb).digest('hex'));
  assert.deepEqual(WebAssembly.Module.imports(new WebAssembly.Module(cb)),[{module:'natk.runtime.diagnostics.v1',name:'panic',kind:'function'}]);
  assert.equal(Buffer.from(overflow).subarray(map.sites[0][5],map.sites[0][6]).toString(),'a+b');
  await select('stack');await click('compile');await waitState('done');
  const stack=await getArtifact(),stackMap=await getMap();assert.equal(stackMap.mode,'stack');
  assert.equal(WebAssembly.Module.imports(new WebAssembly.Module(stack)).length,0);
  await select('ordinary');await click('compile');await waitState('done');
  assert.deepEqual(await getArtifact(),stack);assert.equal(await ev('document.querySelector("#map-download").disabled'),true);
  await select('callback');await ev('document.querySelector("#embed-map").checked=true;document.querySelector("#embed-map").dispatchEvent(new Event("change"));true');
  await click('run');await waitState('error');assert.match(await ev('document.querySelector("#diagnostics").textContent'),/overflow.*site 1/);
  const embedded=await getArtifact();
  assert.equal(WebAssembly.Module.customSections(new WebAssembly.Module(embedded),'natk.runtime-diagnostics.v1').length,1);
  assert.equal((await getMap()).artifact_sha256,createHash('sha256').update(embedded).digest('hex'));
  await ev('document.querySelector("#embed-map").checked=false;document.querySelector("#embed-map").dispatchEvent(new Event("change"));true');
  await select('ordinary');
  console.log('Chrome actual Native reliable callback + external/embedded maps, stack byte-identical ordinary mode');
  await type('fn main()->u64{return 42;}');await click('run');await waitState('done');
 }else assert.equal(reporting,'ordinary');

 // Real download via in-page native Blob URL; no UI filesystem integration needed.
 const bytes=await ev('(async()=>Array.from(new Uint8Array(await (await fetch(document.querySelector("#download-link").href)).arrayBuffer())))()');
 const actual=Buffer.from(bytes);assert(WebAssembly.validate(actual));assert.equal((await WebAssembly.instantiate(actual)).instance.exports._start(),42n);
 console.log('Chrome real published download valid bytes',actual.length,createHash('sha256').update(actual).digest('hex'));
 await click('show-wat');
 await until(()=>ev('document.querySelector("#wat")?.textContent.includes("i64.const 42")'),10000);
 const wat=await ev('document.querySelector("#wat").textContent');
 const native=spawn('wasm2wat',['-'],{stdio:['pipe','pipe','pipe']});
 let nativeWat='',nativeErr='';native.stdout.on('data',x=>nativeWat+=x);native.stderr.on('data',x=>nativeErr+=x);
 native.stdin.end(actual);
 const wstatus=await new Promise(resolve=>native.once('close',resolve));
 assert.equal(wstatus,0,nativeErr);assert.equal(wat.trim(),nativeWat.trim());
 console.log('Chrome WABT disassembler output matches native wasm2wat exactly');
 await until(()=>ev('!document.querySelector("#run").disabled'));

 await type('fn main()->u64{return false;}');await click('run');await waitState('error');
 assert.match(await status(),/301/);assert.equal(await ev('document.querySelector("#download").disabled'),true);
 assert.match(await ev('document.querySelector("#diagnostics").textContent'),/<entry>/);
 console.log('Chrome real compiler diagnostic 301, failed result not downloadable');
 await type('fn main( {');await click('compile');await waitState('error');
 assert.match(await status(),/code/);assert.equal(await ev('document.querySelector("#download").disabled'),true);
 console.log('Chrome malformed source rejected by compiler');
 await type('fn main()->u64{return 19;}');await click('compile');await waitState('done');
 assert.equal(await output(),'');assert.equal(await ev('document.querySelector("#download").disabled'),false);
 console.log('Chrome compile-only result downloadable without running guest');

 await type('#[expect(computation)]fn main()->u64{let mut x:u64=6;x*7}');await click('run');await waitState('done');
 assert.equal(await output(),'42');assert.match(await ev('document.querySelector("#diagnostics").textContent'),/computation/);
 await type('async fn main()->u64{return await test::pending_once(42);}');await click('run');await waitState('error');
 assert.match(await status(),/import/);console.log('Chrome denied actual compiler output with imported host capability');
 await type('x'.repeat(65536));await click('compile');await waitState('error');assert.match(await status(),/budget/);
 console.log('Chrome rejected source beyond framed input budget');
 const loop='fn main()->u64{let mut n:u64=0;while n==0 {n=0;}return n;}';
 await type(loop);await click('run');await waitState('running');await waitState('timeout',9000);
 assert.match(await status(),/timeout|時間/i);
 console.log('Chrome terminated real infinite-loop artifact at deadline');
 await type(loop);await click('run');await waitState('running');await click('stop');await waitState('cancelled');
 await type('fn main()->u64{return 7;}');await click('run');await waitState('done');assert.equal(await output(),'7');
 console.log('Chrome stop cancelled actual running guest; fresh worker rerun returned 7');
 // Module UI + deterministic golden artifact from the same compiler.
 await type('use arithmetic::square; fn main()->u64 {let mut n:u64=4;while n<8{n=n+1;}return square(n)+2;}');
 await click('add-module');
 await ev('document.querySelector(".module-name").value="arithmetic";document.querySelector(".module-source").value="pub fn square(n:u64)->u64{return n*n;}";true');
 await click('run');await waitState('done');assert.equal(await output(),'66');
 const a=Buffer.from(await ev('(async()=>Array.from(new Uint8Array(await (await fetch(document.querySelector("#download-link").href)).arrayBuffer())))()'));
 assert.equal(createHash('sha256').update(a).digest('hex'),proof?proof.native_sample_sha256.arith:'cf6593d4970bc769ee35dbc9bd1794ec82aa39f4d7a90d50072f417ceb38d5b2');
 console.log('Chrome module edit: exact native golden artifact and result 66');
 if(process.env.NATK_SCREENSHOT_DIR){
  const shot=await cdp('Page.captureScreenshot',{format:'png',captureBeyondViewport:true});
  await fs.writeFile(path.join(process.env.NATK_SCREENSHOT_DIR,'playground-desktop.png'),Buffer.from(shot.data,'base64'));
 }

 await cdp('Emulation.setDeviceMetricsOverride',{width:390,height:844,deviceScaleFactor:1,mobile:true});
 await wait(100);
 assert(await ev('document.documentElement.scrollWidth <= innerWidth + 1'));
 console.log('Chrome 390px layout has no horizontal overflow');
 if(process.env.NATK_SCREENSHOT_DIR){
  const shot=await cdp('Page.captureScreenshot',{format:'png',captureBeyondViewport:true});
  await fs.writeFile(path.join(process.env.NATK_SCREENSHOT_DIR,'playground-mobile.png'),Buffer.from(shot.data,'base64'));
 }

 assert.deepEqual(exceptions,[]);
 assert(network.every(x=>x.startsWith(url)||x.startsWith('blob:')||x==='about:blank'||x.startsWith('data:')),'external browser requests: '+network);
 console.log('PASS browser suite; external page requests 0, runtime script exceptions 0');
}finally{
 ws?.close();
 async function stop(p){if(!p||p.exitCode!==null)return;p.kill('SIGTERM');await Promise.race([new Promise(r=>p.once('exit',r)),wait(1500)]);if(p.exitCode===null)p.kill('SIGKILL');}
 await stop(chrome);await stop(server);
 // Chromium may briefly flush child-process profile files after its main
 // process closes. Retry bounded cleanup rather than failing a valid test.
 if(profile)await fs.rm(profile,{recursive:true,force:true,maxRetries:10,retryDelay:100});
}

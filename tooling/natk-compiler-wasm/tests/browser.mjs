// Real Chrome test using a disposable profile and a fixed localhost allowlist.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import {spawn} from 'node:child_process';
import {fileURLToPath} from 'node:url';
const here=path.dirname(fileURLToPath(import.meta.url));
const wasmFile=path.resolve(process.argv[2]||'compiler.wasm');
const files=new Map([
 ['/compiler.wasm',[wasmFile,'application/wasm']],
 ['/tests/browser-runtime.html',[path.join(here,'browser-runtime.html'),'text/html; charset=utf-8']],
 ['/tests/runtime-cases.mjs',[path.join(here,'runtime-cases.mjs'),'text/javascript; charset=utf-8']],
 ['/web/compiler.mjs',[path.join(here,'../web/compiler.mjs'),'text/javascript; charset=utf-8']],
 ['/web/worker.mjs',[path.join(here,'../web/worker.mjs'),'text/javascript; charset=utf-8']],
]);
const server=http.createServer(async(req,res)=>{
 const item=files.get(req.url);if(!item){res.writeHead(404).end();return;}
 try {
  const data=await fs.readFile(item[0]);
  res.writeHead(200,{'Content-Type':item[1],'X-Content-Type-Options':'nosniff',
      'Content-Security-Policy':"default-src 'none'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; connect-src 'self'; worker-src 'self'"});
  res.end(data);
 }catch{res.writeHead(500).end();}
});
let profile,chrome,ws;
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function until(fn,timeout=15000){
 const end=Date.now()+timeout;let last;
 while(Date.now()<end){try{const value=await fn();if(value)return value;}catch(e){last=e;}await sleep(50);}
 throw Error('timeout: '+(last?.message||'condition'));
}
try{
 profile=await fs.mkdtemp(path.join(os.tmpdir(),'natk-compiler-wasm-'));
 await new Promise((resolve,reject)=>{server.once('error',reject);server.listen(0,'127.0.0.1',resolve);});
 const url='http://127.0.0.1:'+server.address().port+'/';
 chrome=spawn(process.env.CHROME||'google-chrome',[
  '--headless=new','--disable-gpu','--disable-dev-shm-usage','--no-first-run','--no-default-browser-check',
  '--disable-background-networking','--disable-component-update','--disable-sync','--no-proxy-server',
  '--remote-debugging-port=0','--remote-debugging-address=127.0.0.1','--user-data-dir='+profile,'about:blank'
 ],{stdio:['ignore','ignore','pipe']});
 let chromeError='';chrome.stderr.on('data',x=>chromeError+=x);
 const port=await until(async()=>{
  if(chrome.exitCode!==null)throw Error('Chrome exited: '+chromeError.slice(-1500));
  return (await fs.readFile(path.join(profile,'DevToolsActivePort'),'utf8')).split('\n')[0];
 });
 const pages=await(await fetch('http://127.0.0.1:'+port+'/json/list')).json();
 const page=pages.find(p=>p.type==='page');
 assert(page);
 ws=new WebSocket(page.webSocketDebuggerUrl);
 await new Promise((resolve,reject)=>{ws.onopen=resolve;ws.onerror=reject;});
 const pending=new Map(),network=[],exceptions=[];
 let seq=0;
 ws.onmessage=ev=>{
   const m=JSON.parse(ev.data);
   if(m.method==='Network.requestWillBeSent')network.push(m.params.request.url);
   if(m.method==='Runtime.exceptionThrown')exceptions.push(m.params.exceptionDetails.text);
   const p=pending.get(m.id);if(p){pending.delete(m.id);m.error?p.reject(Error(JSON.stringify(m.error))):p.resolve(m.result);}
 };
 const cdp=(method,params={})=>new Promise((resolve,reject)=>{
   const id=++seq;pending.set(id,{resolve,reject});ws.send(JSON.stringify({id,method,params}));
 });
 const evaluate=async expression=>{
   const data=await cdp('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});
   if(data.exceptionDetails)throw Error(data.exceptionDetails.exception?.description||data.exceptionDetails.text);
   return data.result.value;
 };
 await cdp('Runtime.enable');await cdp('Network.enable');await cdp('Page.enable');
 await cdp('Page.navigate',{url:url+'tests/browser-runtime.html'});
 const result=await until(()=>evaluate('document.getElementById("result")?.dataset.status'));
 const message=await evaluate('document.getElementById("result").textContent');
 assert.equal(result,'pass',message);
 assert.deepEqual(exceptions,[]);
 assert(network.every(x=>x.startsWith(url)||x==='about:blank'),'unexpected external request: '+network);
 console.log('Chrome actual compiler + Worker',message,'external page requests 0');
}finally{
 ws?.close();
 if(chrome&&chrome.exitCode===null){chrome.kill('SIGTERM');await Promise.race([new Promise(r=>chrome.once('exit',r)),sleep(2000)]);if(chrome.exitCode===null)chrome.kill('SIGKILL');}
 server.close();
 if(profile)await fs.rm(profile,{recursive:true,force:true,maxRetries:10,retryDelay:100});
}

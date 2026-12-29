// Shared real native WebAssembly assertions for Node and an isolated Chrome page.
import {createCompiler} from '../web/compiler.mjs';
function expect(condition,message){if(!condition)throw Error(message);}
const source='use arithmetic::square; fn main()->u64 {let mut n:u64=4;while n<8{n=n+1;}return square(n)+2;}';
const modules=[{path:'arithmetic',source:'pub fn square(n:u64)->u64{return n*n;}'}];
const wrong='fn main()->u64{return false;}';
const hello='use core::result::IoResult;use std::io::stdout;use std::io::write_all;async fn main()->IoResult{let out=stdout()?;return await write_all(out,"Hello, world!\\n");}';
export async function runCases(bytes) {
    const module=await WebAssembly.compile(bytes);
    expect(WebAssembly.Module.imports(module).length===0,'compiler imports external capability');
    const compiler=await createCompiler(module);
    const valid=compiler.compile({source,modules,stdlib:false});
    expect(valid.metadata.status==='ok' && valid.artifact.length>8,'real compile failed');
    expect(valid.metadata.entry_type==='U64','logical entry type missing');
    const instance=await WebAssembly.instantiate(await WebAssembly.compile(valid.artifact),{});
    expect(instance.exports._start()===66n,'actual output result mismatch');
    const snapshot=valid.artifact.slice();
    const failed=compiler.compile({source:wrong});
    expect(failed.metadata.status==='compiler-rejected'&&!failed.artifact,'invalid source artifact leaked');
    expect(failed.metadata.diagnostics.length>0,'missing diagnostics');
    expect(snapshot.every((b,i)=>b===valid.artifact[i]),'success bytes invalidated by reuse');
    const warnings=compiler.compile({source:'#[expect(computation)]fn main()->u64{let mut x:u64=6;x*7}'});
    expect(warnings.metadata.optimization.some(x=>x.property==='computation'&&x.status==='retained'),'actual optimization report missing');
    const unicode=compiler.compile({source:'fn main()->u64{42} // 日本語'});
    expect((await WebAssembly.instantiate(await WebAssembly.compile(unicode.artifact))).exports._start()===42n,'UTF8 source framing broke');
    // This syntax was added after the original compiler-host snapshot.
    const machine=compiler.compile({source:"enum State{First,Body,Other}#[require(branch)]fn parse(state:State)->bool{return 'parse: match state{State::First=>{continue 'parse State::Body;},State::Body=>{break 'parse true;},State::Other=>{break 'parse true;},};}fn main()->u64{let mut s:State=State::First;if parse(s){return match 6{0..=4|6=>42,_=>1/0};}return 0;}"});
    expect(machine.metadata.status==='ok','latest finite/labeled state match rejected');
    expect(machine.metadata.optimization.some(x=>x.property==='branch'&&x.status==='verified'),'actual state-match final branch proof missing');
    expect((await WebAssembly.instantiate(await WebAssembly.compile(machine.artifact))).exports._start()===42n,'latest state-machine output wrong');
    let realOutputCount=0;
    for(const target of ['wasi-p1','wasi-p2','wasi-p3']){
        const compiled=compiler.compile({source:hello,target});
        expect(compiled.metadata.status==='ok'&&compiled.artifact.length>8,'WASI target compile failed '+target);
        expect(compiled.metadata.target===target,'wrong output target');
        expect(compiled.metadata.artifact_kind===(target==='wasi-p1'?'core-module':'component'),'wrong artifact kind');
        realOutputCount++;
    }
    for(const req of [
       {source:'x'.repeat(65536)},
       {source:'\ud800'},
       {source:'fn main()->u64{42}',modules:[{path:'a',source:''},{path:'a',source:''}]},
       {source:'fn main()->u64{42}',modules:[{path:'../x',source:''}]},
    ]) {
       let rejected=false;
       try{compiler.compile(req);}catch{rejected=true;}
       expect(rejected,'adapter accepted invalid input');
    }
    const again=compiler.compile({source:'fn main()->u64{7}'});
    expect((await WebAssembly.instantiate(await WebAssembly.compile(again.artifact))).exports._start()===7n,'instance reuse failed');
    return {coreValue:66,wasiOutputs:realOutputCount,invalidRejected:true,warningReported:true,unicode:true,machineValue:42,reused:true};
}

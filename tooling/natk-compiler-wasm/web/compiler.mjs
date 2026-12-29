// Browser/JavaScript adapter for the versioned compiler transport only.
// No fetches, filesystem access, dependency resolution, or guest execution.
const prefix='natk_compiler_v1_';
const targets=Object.freeze({'core-memoryless':0,'wasi-p1':1,'wasi-p2':2,'wasi-p3':3});
const statuses=Object.freeze(['ok','invalid-request','compiler-rejected','verification-failed','limits-exceeded','invalid-state']);
const encoder=new TextEncoder();
const decoder=new TextDecoder('utf-8',{fatal:true});
const demand=(condition,message)=>{if(!condition)throw Error(message);};
const modulePath=/^[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*$/;

function validUtf16(source) {
    for(let i=0;i<source.length;i++){
        const c=source.charCodeAt(i);
        if(c>=0xD800&&c<=0xDBFF){
            if(++i>=source.length)return false;
            const next=source.charCodeAt(i);
            if(next<0xDC00||next>0xDFFF)return false;
        }else if(c>=0xDC00&&c<=0xDFFF)return false;
    }
    return true;
}

// Lengths are UTF-8 bytes, never JS UTF-16 code units. Explicit module
// names are canonical source registry keys, not paths to open.
export function frameRequest(source, modules, limits) {
    demand(Array.isArray(modules)&&modules.length<=limits.modules,'explicit module count limit exceeded');
    for(const m of modules)demand(m&&typeof m.path==='string'&&typeof m.source==='string','invalid source module');
    const sorted=modules.slice().sort((a,b)=>a.path<b.path?-1:a.path>b.path?1:0);
    const parts=[],seen=new Set();
    let total=0;
    for(const [i,unit] of [{path:'',source},...sorted].entries()){
        const name=unit.path, text=unit.source;
        demand(typeof text==='string'&&text.length<=limits.inputBytes-total,'source byte limit exceeded or invalid source');
        demand(validUtf16(text),'invalid UTF-16 source');
        if(i>0){
            demand(name.length<=limits.modulePathBytes&&modulePath.test(name),'invalid module path');
            demand(!seen.has(name),'duplicate module path');
            seen.add(name);
        }
        const body=encoder.encode(text),header=encoder.encode(name+'\n'+body.length+'\n'),trailer=encoder.encode('\n@\n');
        total+=header.length+body.length+trailer.length;
        demand(total<=limits.inputBytes,'input byte limit exceeded');
        parts.push(header,body,trailer);
    }
    const bytes=new Uint8Array(total);
    let offset=0;
    for(const part of parts){bytes.set(part,offset);offset+=part.length;}
    return bytes;
}

function isHeader(bytes, component) {
    return bytes.length>=8&&bytes[0]===0&&bytes[1]===97&&bytes[2]===115&&bytes[3]===109
        && (component ? bytes[4]===13&&bytes[5]===0&&bytes[6]===1&&bytes[7]===0
                      : bytes[4]===1&&bytes[5]===0&&bytes[6]===0&&bytes[7]===0);
}

// Instantiate a trusted compiler artifact. Browser library deliberately
// exposes no imported host capability. Compile is synchronous; use worker.mjs
// and terminate the Worker from the caller on a CPU/time budget.
export async function createCompiler(input) {
    const module=input instanceof WebAssembly.Module ? input : await WebAssembly.compile(input);
    demand(WebAssembly.Module.imports(module).length===0,'compiler requires unexpected host capabilities');
    const instance=await WebAssembly.instantiate(module,{});
    const e=instance.exports;
    demand(e.memory instanceof WebAssembly.Memory,'missing compiler exchange memory');
    const call=(name,...args)=>{
        const fn=e[prefix+name];
        demand(typeof fn==='function','missing compiler ABI export '+name);
        return fn(...args)>>>0;
    };
    demand(call('version')===1,'unsupported compiler ABI');
    const limits=Object.freeze({
        inputBytes:call('max_input_bytes'),artifactBytes:call('max_artifact_bytes'),
        metadataBytes:call('max_metadata_bytes'),modules:call('max_modules'),
        modulePathBytes:call('max_module_path_bytes'),
    });
    // Only the known v1 ceilings are accepted; a malformed artifact cannot
    // inflate the adapter's own input/output copying budget.
    for(const [key,ceiling] of Object.entries({inputBytes:65536,artifactBytes:1048576,metadataBytes:1048576,modules:64,modulePathBytes:128})){
        demand(limits[key]>0&&limits[key]<=ceiling,'invalid compiler ABI limit '+key);
    }
    let usable=true,busy=false;
    const read=(name,cap)=>{
        const len=call(name+'_len'),ptr=call(name+'_ptr');
        demand(len<=cap,'compiler output byte limit exceeded');
        if(len===0){demand(ptr===0,'empty result has nonzero pointer');return new Uint8Array();}
        const memory=e.memory.buffer;
        demand(ptr>0&&ptr+len<=memory.byteLength,'compiler output out of bounds');
        return new Uint8Array(memory,ptr,len).slice();
    };
    const compile=(request)=>{
        demand(usable&&!busy,'compiler instance is unavailable or already compiling');
        demand(request&&typeof request==='object','invalid compile request');
        const {source,modules=[],target='core-memoryless',stdlib=true}=request;
        demand(typeof target==='string'&&Object.hasOwn(targets,target),'unknown output target');
        demand(typeof stdlib==='boolean','stdlib flag must be boolean');
        const bytes=frameRequest(source,modules,limits);
        busy=true;
        try{
            const ptr=call('alloc',bytes.length);
            const memory=e.memory.buffer;
            demand(ptr!==0&&ptr+bytes.length<=memory.byteLength,'compiler input allocation failed');
            new Uint8Array(memory,ptr,bytes.length).set(bytes);
            const status=call('compile',targets[target],stdlib?1:0);
            const artifact=read('artifact',limits.artifactBytes);
            const metadata=JSON.parse(decoder.decode(read('metadata',limits.metadataBytes)));
            demand(status<statuses.length&&metadata.abi_version===1&&metadata.status===statuses[status]
                &&metadata.artifact_bytes===artifact.length&&Array.isArray(metadata.diagnostics)
                &&Array.isArray(metadata.optimization),'invalid compiler response metadata');
            if(status===0){
                const component=target==='wasi-p2'||target==='wasi-p3';
                demand(metadata.target===target&&metadata.artifact_kind===(component?'component':'core-module')
                    &&isHeader(artifact,component),'wrong compiler output target or encoding');
                // Core module validation is available in the browser.
                // Component artifacts have already been verified by natk-core.
                if(!component)demand(WebAssembly.validate(artifact),'invalid compiled Core Wasm');
                return {metadata,artifact};
            }
            demand(artifact.length===0,'failed compile unexpectedly published bytes');
            return {metadata,artifact:null};
        }catch(e){
            // A trapped compiler might be in a partially mutated Rust state.
            // Do not reuse this instance even if the host can catch the trap.
            usable=false;
            throw e;
        }finally{
            busy=false;
            if(usable){
                try{call('reset');}catch(e){usable=false;throw e;}
            }
        }
    };
    return Object.freeze({compile,limits});
}

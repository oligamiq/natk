#!/usr/bin/env python3
"""Generate native P2/P3 static Component Model runtime adapter source.
No Rust/WAT compilation or third-party tooling occurs when native compiler
compiles user code. This maintainer tool shares the reviewed WAT runtime
fragments with the legacy backend, and verifies all marker operand counts.
"""
from __future__ import annotations
import argparse
from pathlib import Path
import re
import subprocess
import tempfile
import sys

sys.dont_write_bytecode = True
import generate_wasi_p1_adapter as p1

ROOT = p1.ROOT
OUTPUT = ROOT / "bootstrap/wasi_adapter_component.nk"

def skeleton(phase: int, file: bool, directory: Path) -> bytes:
    r=ROOT / f"runtime/wasi/p{phase}"
    def get(name):return (r/(name+".wat")).read_text()
    variant="file_" if file else "stdout_"
    substitutions={
        "DATA":"x", "LEN":"1001", "OK":"1002", "ERR":"1003", "PATH_LEN":"1004",
        "POLICY":"(func $policy (param i64 i64) (result i64) (i64.const 1005))",
        "P1_FILE_DATA":'(data (i32.const 128) "y")' if file else "",
    }
    if phase==2:
        substitutions.update({
            "P2_ACQUISITION":get(variant+"acquisition"),
            "P2_FILE_MEMORY":get("file_memory") if file else "",
            "P2_RUN_BODY":get(variant+"run"),
            "P2_WRITE_BODY":get("write_body"),
            "P2_LOWER":get(variant+"lower"),
            "P2_PROGRAM_IMPORTS":get(variant+"imports"),
            "P2_INSTANCE_IMPORTS":get(variant+"exports"),
            "P2_LOCALS":"(local $requested i64)",
            "P2_NEXT":get("write_next"),
            "P2_COUNT":"(i32.wrap_i64 (local.get $requested))",
            "P2_END":get("write_end"),
        })
    elif phase==3:
        substitutions.update({
            "P3_ACQUISITION":get(variant+"acquisition"),
            "P3_FILE_MEMORY":(r.parent/"p2/file_memory.wat").read_text() if file else "",
            "P3_FUTURE_OPTS":get("file_future_options") if file else "",
            "P3_FILE_LOWER":get("file_lower") if file else "",
            "P3_WRITE_IMPORT":get(variant+"write_import"),
            "P3_FILE_IMPORTS":get("file_imports") if file else "",
            "P3_FILE_GLOBALS":get("file_globals") if file else "",
            "P3_FILE_HELPERS":get("file_helpers") if file else "",
            "P3_FINISH":get("file_finish" if file else "finish"),
            "P3_RUN_BODY":get("file_run" if file else "start_stream"),
            "P3_FILE_CANCEL":get("file_cancel") if file else "",
            "P3_FILE_CALLBACK":get("file_callback") if file else "",
            "P3_FILE_EXPORTS":get("file_exports") if file else "",
            "P3_GLOBAL":get("globals"),
            "P3_SAVE_DESCRIPTOR":get("file_save_descriptor") if file else "",
            "P3_GET_DESCRIPTOR":get(variant+"get_descriptor"),
            "P3_DRIVE":get("policy_drive"),
        })
    else:raise ValueError(phase)
    source=get("command")
    while "{{" in source:
        source=re.sub(r"\{\{([^{}]+)\}\}",lambda m:substitutions[m.group(1)],source)
    wat=directory/"adapter.wat";binary=directory/"adapter.wasm"
    wat.write_text(source)
    subprocess.run(["wasm-tools","parse",str(wat),"-o",str(binary)],check=True)
    subprocess.run(["wasm-tools","validate",str(binary)],check=True)
    return binary.read_bytes()

HEADER = """// Generated reviewed P2/P3 Component Model runtime adapters; do not edit.
use alloc::words::Block;
use alloc::words::length;
use bootstrap::wasm_writer::uleb;
use bootstrap::wasm_writer::sleb;
use bootstrap::wasm_writer::u32_patch_slot;
use bootstrap::wasm_writer::begin_section;
use bootstrap::wasm_writer::end_section;
use bootstrap::artifact_verify::verify_terminal_policy_body;
use bootstrap::wasi_adapter_support::missing;
use bootstrap::wasi_adapter_support::runtime_word;
use bootstrap::wasi_adapter_support::byte_at;
use bootstrap::wasi_adapter_support::check_word;
use bootstrap::wasi_adapter_support::Slice;
use bootstrap::wasi_adapter_support::body;
use bootstrap::wasi_adapter_support::check_data;
use bootstrap::wasi_adapter_support::data_segment;
use bootstrap::wasi_adapter_support::AdapterState;
use bootstrap::wasi_adapter_support::no_adapter;
"""
def component_variant(name,file,data,expected):
    top=list(p1.sections(data))
    modules=[i for i,(kind,*_) in enumerate(top) if kind==1]
    assert len(modules)==2,(name,modules)
    m,p=modules
    def static_range(a,z):return b''.join(raw for kind,raw,_ in top[a:z] if kind!=0)
    pre=data[:8]+static_range(0,m)
    mid=static_range(m+1,p)
    post=static_range(p+1,len(top))
    mdata=top[m][2];pdata=top[p][2]
    assert mdata[:8]==pdata[:8]==b"\x00asm\x01\x00\x00\x00"
    mstatic=mdata[:8];pstatic=pdata[:8];code=None
    seen_data=False
    for k,raw,v in p1.sections(mdata):
        if k==11:
            assert not seen_data
            seen_data=True
            assert v==(b'\x02\x00\x41\x00\x0b\x01x\x00\x41\x80\x01\x0b\x01y' if file else b'\x01\x00\x41\x00\x0b\x01x')
        elif k!=0:
            assert not seen_data
            mstatic+=raw
    assert seen_data
    for k,raw,v in p1.sections(pdata):
        if k==10:
            assert code is None
            code=v
        elif k!=0:
            assert code is None and k!=11
            pstatic+=raw
    assert code is not None
    count,pos=p1.leb(code,0);bodies=[]
    for _ in range(count):
        n,start=p1.leb(code,pos);bodies.append(code[start:start+n]);pos=start+n
    assert pos==len(code)
    policy=[i for i,b in enumerate(bodies) if b==b'\x00\x42\xed\x07\x0b']
    assert len(policy)==1
    policy=policy[0]
    found={}
    for i,b in enumerate(bodies):
        if i==policy:continue
        parts,seen=p1.split_body(b)
        if seen:found[i]=seen
    assert found==expected,(name,found)
    return pre,mstatic,mid,pstatic,post,bodies,policy

def static_functions(name,data):
    blocks=p1.chunks(data)
    groups=[blocks[i:i+24] for i in range(0,len(blocks),24)]
    emitted=[]
    for i,group in enumerate(groups):
        parts=[('static',v,n) for v,n in group]
        emitted.append(f'fn {name}_{i}(out:&mut Block)->bool{{return {p1.guard(p1.calls(parts))};}}')
        emitted.append(f'fn {name}_check_{i}(out:&Block,start:u64,limit:u64)->u64{{let mut p:u64=start;{"".join(p1.checks(parts))}return p;}}')
    emitted.append(f'fn {name}(out:&mut Block)->bool{{return {p1.guard([f"{name}_{i}(&mut out)" for i in range(len(groups))])};}}')
    emitted.append(f'fn {name}_check(out:&Block,start:u64,limit:u64)->u64{{let mut p:u64=start;'+''.join(f'p={name}_check_{i}(&out,p,limit);' for i in range(len(groups)))+'return p;}')
    return emitted

def make_variant(name,file,segments):
    pre,mstatic,mid,pstatic,post,bodies,policy=segments
    text=[]
    for label,data in [('pre',pre),('memory',mstatic),('mid',mid),('program',pstatic),('post',post)]:
        text.extend(static_functions(name+'_'+label,data))
    path_params=',path_len:u64,path_lo:u64,path_hi:u64' if file else ''
    file_data='&&data_segment(&mut out,128,path_len,path_lo,path_hi)' if file else ''
    data_count=2 if file else 1
    before_calls=[]
    after_calls=[]
    before_checks=[]
    after_checks=[]
    for i,b in enumerate(bodies):
        if i==policy:continue
        parts,seen=p1.split_body(b)
        names=list(dict.fromkeys(seen));args=','.join(names)
        extra=','+','.join(f'{s}:u64' for s in names) if seen else ''
        fn=f'{name}_body_{i}'
        if seen:
            text.append(f'fn {fn}(out:&mut Block{extra})->bool{{let slot:u64=u32_patch_slot(&mut out);return slot!=missing()&&{p1.guard(p1.calls(parts))}&&end_section(&mut out,slot);}}')
        else:
            text.append(f'fn {fn}(out:&mut Block)->bool{{return uleb(&mut out,{len(b)})&&{p1.guard(p1.calls(parts))};}}')
        text.append(f'fn {fn}_check(out:&Block,start:u64,limit:u64{extra})->bool{{let mut p:u64=start;{"".join(p1.checks(parts))}return p==limit;}}')
        emit=f'{fn}(&mut out'+(','+args if seen else '')+')'
        verify=f'let b{i}:Slice=body(&out,next_at,code.end);if b{i}.start==missing()||!{fn}_check(&out,b{i}.start,b{i}.end'+(','+args if seen else '')+f'){{return false;}}next_at=b{i}.end;'
        if i<policy:before_calls.append(emit);before_checks.append(verify)
        else:after_calls.append(emit);after_checks.append(verify)
    # P2/P3 source-specific values are only needed after policy in these
    # actual runtime templates. Fail generator if this ceases to be true.
    assert all(not p1.split_body(bodies[i])[1] for i in range(policy))
    text.append(
      f'pub fn {name}_before_policy(out:&mut Block,len:u64,lo:u64,hi:u64{path_params})->AdapterState{{'
      f'if !{name}_pre(&mut out){{return no_adapter();}}'
      'let mem:u64=begin_section(&mut out,1);'
      f'if mem==missing()||!{name}_memory(&mut out){{return no_adapter();}}'
      'let data:u64=begin_section(&mut out,11);'
      f'if data==missing()||!(uleb(&mut out,{data_count})&&data_segment(&mut out,0,len,lo,hi){file_data}){{return no_adapter();}}'
      f'if !end_section(&mut out,data)||!end_section(&mut out,mem)||!{name}_mid(&mut out){{return no_adapter();}}'
      'let module:u64=begin_section(&mut out,1);'
      f'if module==missing()||!{name}_program(&mut out){{return no_adapter();}}'
      'let code:u64=begin_section(&mut out,10);'
      f'if code==missing()||!({p1.guard([f"uleb(&mut out,{len(bodies)})"]+before_calls)}){{return no_adapter();}}'
      'return AdapterState{module:module,code:code};}'
    )
    post_params=',path_len:u64' if file else ''
    text.append(f'pub fn {name}_after_policy(out:&mut Block,state:AdapterState,len:u64,ok:u64,err:u64{post_params})->bool{{'
                f'return state.module!=missing()&&state.code!=missing()&&{p1.guard(after_calls)}&&end_section(&mut out,state.code)&&end_section(&mut out,state.module)&&{name}_post(&mut out);}}')
    file_check='q=check_data(&out,q,data.end,128,path_len,path_lo,path_hi);' if file else ''
    text.append(
      f'pub fn {name}_verify(out:&Block,len:u64,lo:u64,hi:u64,ok:u64,err:u64{path_params})->bool{{'
      'if len>16||ok>1||err>1||ok==err{return false;}let limit:u64=length(&out);'
      f'let pre:u64={name}_pre_check(&out,0,limit);'
      'if pre==missing()||byte_at(&out,pre,limit)!=1{return false;}'
      'let mem:Slice=body(&out,pre+1,limit);if mem.start==missing(){return false;}'
      f'let mem_body:u64={name}_memory_check(&out,mem.start,mem.end);'
      'if mem_body==missing()||byte_at(&out,mem_body,mem.end)!=11{return false;}'
      'let data:Slice=body(&out,mem_body+1,mem.end);'
      f'if data.start==missing()||data.end!=mem.end||byte_at(&out,data.start,data.end)!={data_count}{{return false;}}'
      'let mut q:u64=check_data(&out,data.start+1,data.end,0,len,lo,hi);'
      +file_check+
      'if q!=data.end{return false;}'
      f'let mid:u64={name}_mid_check(&out,mem.end,limit);'
      'if mid==missing()||byte_at(&out,mid,limit)!=1{return false;}'
      'let program:Slice=body(&out,mid+1,limit);if program.start==missing(){return false;}'
      f'let pro:u64={name}_program_check(&out,program.start,program.end);'
      'if pro==missing()||byte_at(&out,pro,program.end)!=10{return false;}'
      'let code:Slice=body(&out,pro+1,program.end);'
      f'if code.start==missing()||code.end!=program.end||byte_at(&out,code.start,code.end)!={len(bodies)}{{return false;}}'
      'let mut next_at:u64=code.start+1;'
      +''.join(before_checks)+
      'let policy:Slice=body(&out,next_at,code.end);if policy.start==missing()||!verify_terminal_policy_body(&out,policy.start,policy.end){return false;}next_at=policy.end;'
      +''.join(after_checks)+
      f'if next_at!=code.end{{return false;}}return {name}_post_check(&out,program.end,limit)==limit;}}'
    )
    return '\n\n'.join(text)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check",action="store_true")
    args=parser.parse_args()
    specs=[
        (2,"p2_stdout",False,{3:["len","len"],4:["err","ok"],5:["ok"]}),
        (2,"p2_file",True,{3:["len","len"],4:["err","ok"],5:["path_len","ok"]}),
        (3,"p3_stdout",False,{1:["err","ok"],5:["ok"],7:["len","len","len"]}),
        (3,"p3_file",True,{1:["err","ok"],6:["ok"],13:["len","len","len"],14:["path_len"]}),
    ]
    generated=[HEADER]
    with tempfile.TemporaryDirectory() as temporary:
        path=Path(temporary)
        for phase,name,file,expected in specs:
            wasm=skeleton(phase,file,path)
            assert wasm[:8]==b"\x00asm\x0d\x00\x01\x00"
            generated.append(make_variant(name,file,component_variant(name,file,wasm,expected)))
    source="\n\n".join(generated)+"\n"
    if args.check:
        if OUTPUT.read_text()!=source:raise SystemExit("stale generated component adapter; rerun generator")
    else:OUTPUT.write_text(source)

if __name__=="__main__":main()

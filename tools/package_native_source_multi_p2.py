#!/usr/bin/env python3
"""Package a validated Core source program with an explicit bounded file map."""
from __future__ import annotations
import argparse
from pathlib import Path
import re
import subprocess
import tempfile
from package_native_compiler_p2 import bounded, embed_compiler
from package_native_source_p2 import alias, mount, check_core, RUNTIME as SINGLE, STORAGE

ROOT = Path(__file__).resolve().parents[1]
MULTI = ROOT/"runtime/native-source-multi-p2"


def replace_once(text, old, new):
    if text.count(old) != 1:
        raise ValueError("incompatible existing P2 template")
    return text.replace(old, new)


def u32(n):
    return n.to_bytes(4, "little")


def escaped(data):
    return "".join(f"\\{v:02x}" for v in data)


def basename(s):
    if not re.fullmatch(r"[A-Za-z0-9._-]{1,64}",s) or s in (".",".."):
        raise argparse.ArgumentTypeError("expected single safe basename (1..64 bytes)")
    return s


def configuration(bindings):
    if not 1 <= len(bindings) <= 64:
        raise ValueError("explicit source bindings must number 1..64")
    entries = sorted((alias(a), mount(m), basename(b)) for a,m,b in bindings)
    if len({a for a,_,_ in entries}) != len(entries):
        raise ValueError("duplicate source alias")
    mounts = sorted({m for _,m,_ in entries})
    table = bytearray()
    for a,m,b in entries:
        table.extend(u32(len(a))+a.encode().ljust(16,b"\0"))
        table.extend(u32(len(b))+b.encode().ljust(64,b"\0"))
        table.extend(u32(mounts.index(m))+b"\0"*4)
    dirs = b"".join(u32(len(m))+m.encode().ljust(64,b"\0") for m in mounts)
    assert len(table)==96*len(entries) and len(dirs)==68*len(mounts)
    return entries,mounts,bytes(table),dirs


def render_wat(a, publication):
    entries,mounts,table,dirs=configuration(a.binding)
    bindings_at=12288
    mounts_at=bindings_at+len(table)
    state=(mounts_at+len(dirs)+31)&~31
    meta=(state+16*len(entries)+31)&~31
    arena=meta+a.block_slots*32
    pages=(arena+a.arena_words*8+65535)//65536
    storage=STORAGE.read_text()
    storage=storage[:storage.index("(func $input_check")]+storage[storage.index('(func (export "provider_open")'):storage.index('(func (export "block_report")')]
    storage="\n".join(line for line in storage.splitlines()
                      if not line.startswith(("(global $input_", "(global $diagnostics")))
    transport=(SINGLE/"transport.wat").read_text()
    start=transport.index(' (if (i32.or (i32.eq (global.get $source_state)')
    end=transport.index(' (if (i32.eqz (i32.const {{PUBLICATION}}))',start)
    transport=transport[:start]+''' (if (i32.or (call $settle_sources) (i32.eq (global.get $provider_state) (i32.const 1)))
  (then (call $report_error (i32.const 320) (i32.const 27)) (return (i32.const 1))))
'''+transport[end:]
    template=(SINGLE/"command.wat").read_text()
    old='''  (data (i32.const 128) "{{ALIAS}}")
  (data (i32.const 160) "{{BASENAME}}")
  (data (i32.const 192) "{{MOUNT}}")'''
    template=replace_once(template,old,f'  (data (i32.const {bindings_at}) "{escaped(table)}")\n  (data (i32.const {mounts_at}) "{escaped(dirs)}")')
    template=replace_once(template,'(i32.gt_u (local.get $size) (i32.const 4096))','(i32.gt_u (local.get $size) (i32.const 8192))')
    template=replace_once(template,'(i32.sub (i32.const 8192) (local.get $p))','(i32.sub (i32.const 12288) (local.get $p))')
    values=dict(META=meta,ARENA=arena,PAGES=pages,WORDS=a.arena_words,SLOTS=a.block_slots,
                STORAGE=storage,SOURCE=(MULTI/"source.wat").read_text(),TRANSPORT=transport,
                FILESYSTEM=(SINGLE/"filesystem.wat").read_text(),PUBLICATION=int(publication),
                BINDINGS=bindings_at,MOUNTS=mounts_at,SOURCESTATE=state,BINDINGCOUNT=len(entries),MOUNTCOUNT=len(mounts))
    while "{{" in template:
        template=re.sub(r"\{\{([A-Z]+)\}\}",lambda m:str(values[m[1]]),template)
    return template


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("program",type=Path)
    p.add_argument("output",type=Path)
    p.add_argument("--binding",action="append",nargs=3,required=True,metavar=("ALIAS","MOUNT","BASENAME"))
    p.add_argument("--arena-words",required=True,type=bounded(8*1024*1024))
    p.add_argument("--block-slots",required=True,type=bounded(65536))
    a=p.parse_args()
    if a.output.exists():p.error("output already exists")
    subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(a.program)],check=True)
    binary=a.program.read_bytes()
    try:
        publication=check_core(binary)
        wat=render_wat(a,publication)
    except (ValueError,IndexError,argparse.ArgumentTypeError) as e:
        p.error(str(e))
    with tempfile.TemporaryDirectory() as d:
        source,output=Path(d)/"command.wat",Path(d)/"command.wasm"
        source.write_text(wat)
        subprocess.run(["wasm-tools","parse",str(source),"-o",str(output)],check=True)
        output.write_bytes(embed_compiler(output.read_bytes(),binary))
        subprocess.run(["wasm-tools","validate",str(output)],check=True)
        with a.output.open("xb") as f:f.write(output.read_bytes())


if __name__=="__main__":
    main()

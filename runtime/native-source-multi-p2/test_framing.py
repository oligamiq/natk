#!/usr/bin/env python3
"""Stock native framer over explicit multi-file P2 grants; development oracle only."""
import argparse
import re
from pathlib import Path
import subprocess
import sys

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT))
from tools.bundle_bootstrap import source_modules, frame
sys.path.insert(0,str(ROOT/"tools"))
from package_native_compiler_p2 import sections

p=argparse.ArgumentParser()
p.add_argument("evidence",type=Path)
p.add_argument("--framer",required=True,type=Path)
p.add_argument("--compiler",required=True,type=Path)
p.add_argument("--compiler-reference",required=True,type=Path)
p.add_argument("--small-only",action="store_true",help="only quick source/shape/malformed checks")
args=p.parse_args()
D=args.evidence;D.mkdir()
TOOL=ROOT/"tools/package_native_source_multi_p2.py"

def run(cmd, **kwargs):
    return subprocess.run([str(c) for c in cmd],check=True,**kwargs)

def packaging(name, modules, distinct_long_mounts=False):
    case=D/name;case.mkdir()
    contents=[(path,file.read_bytes()) for path,file in modules]
    reference=b"".join(frame(path,data) for path,data in contents)
    manifest=case/"manifest"
    manifest.write_bytes(b"".join(f"source{i:02}\t{len(data)}\t{path}\n".encode() for i,(path,data) in enumerate(contents)))
    bindings=[("manifest","/manifest","manifest")]
    grants={case:"/manifest"}
    for i,(_,file) in enumerate(modules):
        if file.parent not in grants:
            mount=f"/m{len(grants):02}"
            if distinct_long_mounts: mount=mount+"x"*(64-len(mount))
            grants[file.parent]=mount
        bindings.append((f"source{i:02}",grants[file.parent],file.name))
    budget=16385+len(reference)+max(len(data) for _,data in contents)+1
    command=case/"framer.p2.wasm"
    base=[sys.executable,TOOL,args.framer,command,"--arena-words",budget,"--block-slots",3]
    for binding in reversed(bindings):base += ["--binding",*binding]
    run(base)
    run(["wasm-tools","validate",command])
    modules_raw=[data for tag,_,data in sections(command.read_bytes()) if tag==1]
    assert len(modules_raw)==4 and modules_raw[2]==args.framer.read_bytes()
    wat=run(["wasm-tools","print",command],capture_output=True,text=True).stdout
    memories=re.findall(r"\(memory \(;0;\) (\d+) (\d+)\)",wat)
    state=(12288+96*len(bindings)+68*len(grants)+31)&~31
    meta=(state+16*len(bindings)+31)&~31
    pages=str((meta+3*32+budget*8+65535)//65536)
    assert memories==[(pages,pages),(pages,pages)] and "memory.grow" not in wat
    wit=run(["wasm-tools","component","wit",command],capture_output=True,text=True).stdout
    imports=re.findall(r"^  import ([^;]+);$",wit,re.MULTILINE)
    assert imports==["wasi:io/error@0.2.12","wasi:io/streams@0.2.12","wasi:cli/stdout@0.2.12","wasi:cli/stderr@0.2.12","wasi:clocks/wall-clock@0.2.12","wasi:filesystem/types@0.2.12","wasi:filesystem/preopens@0.2.12"]
    (case/"component.wit").write_text(wit)
    options=[item for directory,mount in reversed(list(grants.items())) for item in ["--dir",f"{directory}::{mount}"]]
    result=run(["wasmtime","run",*options,command],capture_output=True,timeout=120)
    assert result.stdout==reference,(name,len(result.stdout),len(reference),result.stderr)
    (case/"reference.nkb").write_bytes(reference)
    (case/"actual.nkb").write_bytes(result.stdout)
    print(name,"exact",len(reference),len(bindings),"files",len(grants),"mounts",flush=True)
    return case,command,options,base,budget

# Distinct real sources, CRLF/Japanese, actual stock compiled result.
small=D/"small-inputs";small.mkdir()
root_dir=small/"root";root_dir.mkdir()
module_dir=small/"modules";module_dir.mkdir()
main=root_dir/"main.nk";main.write_bytes(b"use alpha::value;use beta::other;fn main()->u64{return value()+other();}\n")
alpha=module_dir/"alpha.nk";alpha.write_bytes("pub fn value()->u64{return 40;}\r\n// 日本語\n".encode())
beta=module_dir/"beta.nk";beta.write_bytes(b"pub fn other()->u64{return 2;}\n")
case,command,options,_,_=packaging("small",[("",main),("alpha",alpha),("beta",beta)])
compiled=run(["wasmtime","run",args.compiler],input=(case/"actual.nkb").read_bytes(),capture_output=True,timeout=120)
program=case/"program.wasm";program.write_bytes(compiled.stdout)
assert run(["wasmtime","run",program],capture_output=True).stdout.strip()==b"42"
original=beta.read_bytes()
for bad in [original+b"x",original[:-1],b"\xff"+original[1:]]:
    beta.write_bytes(bad)
    result=subprocess.run(["wasmtime","run",*options,command],capture_output=True,timeout=10)
    assert result.returncode!=0 and not result.stdout
beta.write_bytes(original)
print("malformed-size/UTF8 REJECTED",flush=True)
if args.small_only:
    print("MULTI_P2_SMALL_OK",flush=True)
    sys.exit(0)

# Actual framer self-host; reference renderer is test-only oracle.
framer_modules=[
    ("",ROOT/"tooling/native-nkb-framer/main.nk"),
    ("alloc::publish",ROOT/"library/alloc/publish.nk"),
    ("alloc::words",ROOT/"library/alloc/words.nk"),
    ("bootstrap::unicode",ROOT/"bootstrap/unicode.nk"),
    ("std::fs::source",ROOT/"library/std/fs/source.nk"),
]
case,command,options,base,budget=packaging("own-source",framer_modules)
compiled=run(["wasmtime","run",args.compiler],input=(case/"actual.nkb").read_bytes(),capture_output=True,timeout=120)
assert compiled.stdout==args.framer.read_bytes()
(case/"recompiled.raw.wasm").write_bytes(compiled.stdout)
run(["wasm-tools","validate",case/"recompiled.raw.wasm"])

# Refusal must produce no framed stdout, before caller receives any artifact.
for name,flags in [
    ("missing",options[:-2]),
    ("extra",options+["--dir",f"{case}::/extra"]),
    ("wrong",options[:-2]+["--dir",f"{case}::/wrong"]),
    ("duplicate",options+options[-2:]),
]:
    r=subprocess.run(["wasmtime","run",*flags,command],capture_output=True,timeout=10)
    assert r.returncode!=0 and not r.stdout,(name,r)
    print(name,"REJECTED",r.returncode,flush=True)
for name,variant in [
    ("budget",["--arena-words",str(budget-1)]),
    ("slots",["--block-slots","2"]),
]:
    new=case/(name+".wasm")
    cmd=base.copy();cmd[3]=new;cmd+=variant
    run(cmd)
    r=subprocess.run(["wasmtime","run",*options,new],capture_output=True,timeout=10)
    assert r.returncode!=0 and not r.stdout,(name,r)
    print(name,"REJECTED",r.returncode,flush=True)
for name,variant in [
    ("duplicate-alias",["--binding","manifest","/manifest","manifest"]),
    ("bad-alias",["--binding","../bad","/manifest","manifest"]),
    ("bad-basename",["--binding","bad","/manifest","../manifest"]),
    ("bad-mount",["--binding","bad","/a/b","manifest"]),
]:
    new=case/(name+".wasm");cmd=base.copy();cmd[3]=new;cmd+=variant
    r=subprocess.run([str(c) for c in cmd],capture_output=True)
    assert r.returncode!=0 and not new.exists(),(name,r)
    print(name,"REJECTED",r.returncode,flush=True)
# Omit one binding without removing its grant if it shares a directory.
new=case/"missing-alias.wasm";cmd=base.copy();cmd[3]=new
at=cmd.index("source01");cmd=cmd[:at-1]+cmd[at+3:]
run(cmd)
r=subprocess.run(["wasmtime","run",*options,new],capture_output=True,timeout=10)
assert r.returncode!=0 and not r.stdout
print("missing-alias REJECTED",r.returncode,flush=True)

# Full actual previous compiler source tree, including basenames >16 bytes.
case,*_=packaging("compiler-tree",source_modules())
compiled=run(["wasmtime","run",args.compiler],input=(case/"actual.nkb").read_bytes(),capture_output=True,timeout=120)
assert compiled.stdout==args.compiler_reference.read_bytes()
(case/"recompiled.raw.wasm").write_bytes(compiled.stdout)
run(["wasm-tools","validate",case/"recompiled.raw.wasm"])
print("full native compiler exact",len(compiled.stdout),flush=True)
# Exercise the real 64-entry / 64-distinct-mount bound, including long names
# requiring larger bounded canonical scratch. Each selected file is empty.
many=D/"max-inputs";many.mkdir()
units=[]
for i in range(63):
    d=many/f"dir{i:02}";d.mkdir();f=d/"empty.nk";f.touch()
    units.append(("" if i==0 else f"m{i:02}",f))
case,command,options,base,budget=packaging("max",units,True)
new=case/"too-many.wasm";cmd=base.copy();cmd[3]=new;cmd+=["--binding","extra","/manifest","manifest"]
r=subprocess.run([str(c) for c in cmd],capture_output=True)
assert r.returncode!=0 and not new.exists()
print("65 bindings REJECTED",r.returncode,flush=True)
print("MULTI_P2_FRAMING_OK",flush=True)

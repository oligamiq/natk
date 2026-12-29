#!/usr/bin/env python3
"""Stock multi-file adapter probes with intentionally valid raw Core guests."""
from pathlib import Path
import subprocess
import sys
import resource

ROOT=Path(__file__).resolve().parents[2]
TOOL=ROOT/"tools/package_native_source_multi_p2.py"
resource.setrlimit(resource.RLIMIT_CORE,(0,0))
D=Path(sys.argv[1]);D.mkdir()
left=D/"left";left.mkdir();(left/"data.txt").write_bytes(b"abc")
right=D/"right";right.mkdir();(right/"data.txt").write_bytes(b"XYZ")
symlink=D/"symlink";symlink.mkdir();(symlink/"data.txt").symlink_to(right/"data.txt")
directory=D/"directory";directory.mkdir();(directory/"data.txt").mkdir()
fifo=D/"fifo";fifo.mkdir()
import os
os.mkfifo(fifo/"data.txt")
IMPORTS = """
(import "natk.source.v1" "source_open" (func $open (param i64 i64 i64) (result i64 i64)))
(import "natk.source.v1" "source_read" (func $read (param i64 i64 i64) (result i64 i64 i64 i64)))
(import "natk.source.v1" "source_close" (func $close (param i64)))
(import "natk.storage.v1" "provider_open" (func $po (result i64 i64)))
(import "natk.storage.v1" "block_alloc" (func $ba (param i64 i64) (result i64 i64 i64)))
(import "natk.storage.v1" "block_len" (func $bl (param i64) (result i64 i64)))
(import "natk.storage.v1" "block_get" (func $bg (param i64 i64) (result i64 i64 i64)))
(import "natk.storage.v1" "block_push" (func $bp (param i64 i64) (result i64 i64 i64)))
(import "natk.storage.v1" "block_set" (func $bs (param i64 i64 i64) (result i64 i64 i64)))
(import "natk.storage.v1" "block_truncate" (func $bt (param i64 i64) (result i64 i64 i64)))
(import "natk.storage.v1" "block_close" (func $bc (param i64)))
(import "natk.storage.v1" "provider_close" (func $pc (param i64) (result i64 i64)))
(func $eq (param $a i64) (param $b i64) (if (i64.ne (local.get $a) (local.get $b)) (then unreachable)))
"""
TOKEN=-9223372036854775808
def opn(alias,tag,value):
    packed=int.from_bytes(alias.encode(),"little")
    return f'(call $open (i64.const {len(alias)}) (i64.const {packed}) (i64.const 0)) (call $eq (i64.const {value})) (call $eq (i64.const {tag}))'
A=opn("first",0,TOKEN)
B=opn("second",0,TOKEN+1)
CLOSE=lambda i:f'(call $close (i64.const {TOKEN+i}))'
PO='(call $po) (call $eq (i64.const 2)) (call $eq (i64.const 0))'
PC='(call $pc (i64.const 2)) (call $eq (i64.const 0)) (call $eq (i64.const 0))'
ALLOC=lambda n:f'(call $ba (i64.const 2) (i64.const {n})) (call $eq (i64.const 2)) (local.set $b) (call $eq (i64.const 0))'
BC='(call $bc (local.get $b))'
READ=lambda i,n,tag,payload:f'(call $read (i64.const {TOKEN+i}) (local.get $b) (i64.const {n})) (call $eq (local.get $b)) (call $eq (i64.const {TOKEN+i})) (call $eq (i64.const {payload})) (call $eq (i64.const {tag}))'
GET=lambda i,n:f'(call $bg (local.get $b) (i64.const {i})) (call $eq (local.get $b)) (call $eq (i64.const {n})) (call $eq (i64.const 0))'
LEN=lambda n:f'(call $bl (local.get $b)) (call $eq (local.get $b)) (call $eq (i64.const {n}))'
TRUNCATE='(call $bt (local.get $b) (i64.const 0)) (call $eq (local.get $b)) (call $eq (i64.const 0)) (call $eq (i64.const 0))'

def run(name,body,expected=b"",ok=False,error=None,publication=False,other=right):
    wat,raw,command=(D/(name+s) for s in (".wat",".core.wasm",".wasm"))
    imports=('(import "natk.output.v1" "block_publish" (func $pub (param i64) (result i64 i64)))' if publication else '')+IMPORTS
    wat.write_text('(module '+imports+'(func (export "_start") (result i64) (local $b i64) '+body+'))')
    subprocess.run(["wasm-tools","parse",wat,"-o",raw],check=True)
    subprocess.run(["wasm-tools","strip","--all",raw,"-o",raw],check=True)
    subprocess.run(["wasm-tools","validate",raw],check=True)
    subprocess.run([sys.executable,TOOL,raw,command,"--binding","second","/right","data.txt","--binding","first","/left","data.txt","--arena-words","4","--block-slots","1"],check=True)
    r=subprocess.run(["wasmtime","run","--dir",f"{left}::/left","--dir",f"{other}::/right",command],capture_output=True,timeout=10)
    assert (r.returncode==0)==ok and r.stdout==expected,(name,r)
    if error is not None:assert error in r.stderr,(name,r)
    print(name,"OK",r.returncode)

run("concurrent-offsets",PO+ALLOC(2)+A+B+READ(0,1,0,1)+GET(0,97)+TRUNCATE+READ(1,3,2,2)+LEN(0)+READ(1,2,0,2)+GET(0,88)+GET(1,89)+TRUNCATE+READ(0,2,0,2)+GET(0,98)+GET(1,99)+CLOSE(0)+TRUNCATE+READ(1,2,0,1)+GET(0,90)+TRUNCATE+READ(1,2,1,0)+opn("first",1,1)+CLOSE(1)+BC+PC+'(i64.const 42)',ok=True,expected=b"42\n")
run("no-double-open",A+opn("first",1,1)+B+opn("second",1,1)+CLOSE(0)+CLOSE(1)+'(i64.const 0)',ok=True,expected=b"0\n")
run("stale-source",A+B+CLOSE(0)+CLOSE(0)+'(i64.const 0)',error=b"unreachable")
run("wrong-owner",A+B+CLOSE(2)+'(i64.const 0)',error=b"unreachable")
run("leak-two",A+B+'(i64.const 0)',error=b"unsettled source resources")
run("leak-one-after-publication",PO+ALLOC(1)+A+B+CLOSE(0)+'(call $bp (local.get $b) (i64.const 42)) drop drop drop (call $pub (local.get $b)) drop drop '+PC+'(i64.const 0)',publication=True,error=b"unsettled source resources")
for kind,path in [("symlink",symlink),("directory",directory),("fifo",fifo)]:
    run(kind,A+opn("second",1,1)+CLOSE(0)+'(i64.const 1)',other=path,ok=True,expected=b"1\n")
assert (left/"data.txt").read_bytes()==b"abc"
assert (right/"data.txt").read_bytes()==b"XYZ"
print("MULTI_P2_OWNERS_OK")

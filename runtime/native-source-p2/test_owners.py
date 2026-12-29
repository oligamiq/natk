#!/usr/bin/env python3
"""Real stock P2 adapter owner protocol probes plus explicit read-error fault injection."""
from pathlib import Path
from types import SimpleNamespace
import subprocess
import resource
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/"tools"))
from package_native_source_p2 import render_wat, check_core, embed_compiler

resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
D = Path(sys.argv[1]); D.mkdir()
FILES = D/"files"; FILES.mkdir()
(FILES/"chosen.txt").write_bytes(b"a"*4096+b"bc")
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
TOKEN = -9223372036854775808
PACKED = int.from_bytes(b"main.nk","little")
OPEN = f'(call $open (i64.const 7) (i64.const {PACKED}) (i64.const 0)) (call $eq (i64.const {TOKEN})) (call $eq (i64.const 0))'
CLOSE = f'(call $close (i64.const {TOKEN}))'
PO = '(call $po) (call $eq (i64.const 2)) (call $eq (i64.const 0))'
PC = '(call $pc (i64.const 2)) (call $eq (i64.const 0)) (call $eq (i64.const 0))'
ALLOC = lambda n: f'(call $ba (i64.const 2) (i64.const {n})) (call $eq (i64.const 2)) (local.set $b) (call $eq (i64.const 0))'
BC = '(call $bc (local.get $b))'
LEN = lambda n: f'(call $bl (local.get $b)) (call $eq (local.get $b)) (call $eq (i64.const {n}))'
READ = lambda n,tag,payload: f'(call $read (i64.const {TOKEN}) (local.get $b) (i64.const {n})) (call $eq (local.get $b)) (call $eq (i64.const {TOKEN})) (call $eq (i64.const {payload})) (call $eq (i64.const {tag}))'
GET = lambda i,n: f'(call $bg (local.get $b) (i64.const {i})) (call $eq (local.get $b)) (call $eq (i64.const {n})) (call $eq (i64.const 0))'
TRUNCATE = '(call $bt (local.get $b) (i64.const 0)) (call $eq (local.get $b)) (call $eq (i64.const 0)) (call $eq (i64.const 0))'


def run(name, body, *, ok=False, expected=b"", error=None, fault=False, publication=False):
    raw, wat, command = (D/(name+s) for s in (".core.wasm",".wat",".wasm"))
    imports=('(import "natk.output.v1" "block_publish" (func $pub (param i64) (result i64 i64)))' if publication else '')+IMPORTS
    wat.write_text('(module '+imports+'(func (export "_start") (result i64) (local $b i64) '+body+'))')
    subprocess.run(["wasm-tools","parse",wat,"-o",raw],check=True)
    subprocess.run(["wasm-tools","strip","--all",raw,"-o",raw],check=True)
    subprocess.run(["wasm-tools","validate",raw],check=True)
    if fault:
        # Same production adapter and real stock filesystem imports, except
        # this test-only lowering shim returns a single real ABI error tag.
        # It deliberately does not claim a physical filesystem failure.
        binary=raw.read_bytes()
        spec=SimpleNamespace(block_slots=2,arena_words=4096,alias="main.nk",basename="chosen.txt",mount="/source")
        template=render_wat(spec,check_core(binary))
        before='(import "" "file-read" (func $file_read (param i32 i64 i64 i32)))'
        assert template.count(before)==1
        template=template.replace(before,before.replace("$file_read","$real_read"))
        before=';; One explicit alias, opened at most once. Core file owner never reuses.'
        assert template.count(before)==1
        template=template.replace(before,'''
(global $fault_once (mut i32) (i32.const 0))
(func $file_read (param $fd i32) (param $n i64) (param $offset i64) (param $ret i32)
 (if (i32.eqz (global.get $fault_once)) (then
   (global.set $fault_once (i32.const 1)) (i32.store8 (local.get $ret) (i32.const 1))
   (i32.store8 offset=4 (local.get $ret) (i32.const 13)) (return)))
 (call $real_read (local.get $fd) (local.get $n) (local.get $offset) (local.get $ret)))
'''+before)
        wat.write_text(template)
        subprocess.run(["wasm-tools","parse",wat,"-o",command],check=True)
        command.write_bytes(embed_compiler(command.read_bytes(),binary))
        subprocess.run(["wasm-tools","validate",command],check=True)
    else:
        subprocess.run([sys.executable,ROOT/"tools/package_native_source_p2.py",raw,command,"--alias","main.nk","--basename","chosen.txt","--mount","/source","--arena-words","4096","--block-slots","2"],check=True)
    r=subprocess.run(["wasmtime","run","--dir",f"{FILES}::/source",command],capture_output=True,timeout=10)
    assert (r.returncode==0)==ok,(name,r)
    assert r.stdout==expected,(name,r)
    if error is not None: assert error in r.stderr,(name,r)
    print(name,"OK",r.returncode)


run("4096-and-short",PO+ALLOC(4096)+OPEN+READ(4096,0,4096)+LEN(4096)+GET(0,97)+GET(4095,97)+TRUNCATE+READ(4,0,2)+GET(0,98)+GET(1,99)+LEN(2)+TRUNCATE+READ(4,1,0)+CLOSE+BC+PC+'(i64.const 42)',ok=True,expected=b"42\n")
run("expired-source",OPEN+CLOSE+CLOSE+'(i64.const 0)',error=b"unreachable")
run("wrong-source",PO+ALLOC(1)+OPEN+'(call $read (i64.const 3) (local.get $b) (i64.const 1)) drop drop drop drop (i64.const 0)',error=b"unreachable")
run("wrong-block",OPEN+f'(call $read (i64.const {TOKEN}) (i64.const 42) (i64.const 0)) drop drop drop drop (i64.const 0)',error=b"unreachable")
run("source-leak",OPEN+'(i64.const 0)',error=b"unsettled source resources")
run("block-leak",PO+ALLOC(1)+OPEN+CLOSE+'(i64.const 0)',error=b"unsettled source resources")
run("no-reuse",OPEN+CLOSE+f'(call $open (i64.const 7) (i64.const {PACKED}) (i64.const 0)) (call $eq (i64.const 1)) (call $eq (i64.const 1)) (i64.const 1)',ok=True,expected=b"1\n")
run("failure-after-publish",PO+ALLOC(1)+OPEN+'(call $bp (local.get $b) (i64.const 42)) drop drop drop (call $pub (local.get $b)) drop drop '+CLOSE+PC+'(i64.const 99)',publication=True,error=b"99\n")
run("unsettled-after-publish",PO+ALLOC(1)+OPEN+'(call $bp (local.get $b) (i64.const 42)) drop drop drop (call $pub (local.get $b)) drop drop '+PC+'(i64.const 0)',publication=True,error=b"unsettled source resources")
run("injected-read-error",PO+ALLOC(4)+OPEN+READ(4,2,3)+LEN(0)+READ(4,0,4)+GET(0,97)+LEN(4)+CLOSE+BC+PC+'(i64.const 0)',ok=True,expected=b"0\n",fault=True)

# Independently Wasm-valid but unauthorized raw ABI/shape cases.
for name, imports, result, extra in [
    ("wrong-signature", IMPORTS.replace("(result i64 i64 i64 i64)", "(result i64 i64 i64)"),"i64",""),
    ("duplicate-import", '(import "natk.source.v1" "source_open" (func (param i64 i64 i64) (result i64 i64)))'+IMPORTS,"i64",""),
    ("extra-import", '(import "natk.input.v1" "input_open" (func (result i64 i64)))'+IMPORTS,"i64",""),
    ("guest-memory",IMPORTS,"i64","(memory 1 1)"),
    ("wrong-entry",IMPORTS,"i32",""),
]:
    raw, wat, command = (D/(name+s) for s in (".core.wasm",".wat",".wasm"))
    wat.write_text('(module '+imports+extra+f'(func (export "_start") (result {result}) ({result}.const 0)))')
    subprocess.run(["wasm-tools","parse",wat,"-o",raw],check=True)
    subprocess.run(["wasm-tools","strip","--all",raw,"-o",raw],check=True)
    subprocess.run(["wasm-tools","validate",raw],check=True)
    r=subprocess.run([sys.executable,ROOT/"tools/package_native_source_p2.py",raw,command,"--alias","main.nk","--basename","chosen.txt","--mount","/source","--arena-words","4","--block-slots","1"],capture_output=True)
    assert r.returncode!=0 and not command.exists(),(name,r)
    print(name,"REJECTED",r.returncode)

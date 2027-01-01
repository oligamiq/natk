#!/usr/bin/env python3
"""Actual Native bounded static panic source-only coverage, never artifacts."""
from pathlib import Path
import argparse
import subprocess
import tempfile
from bundle_bootstrap import ROOT, source_modules, frame
from test_native_trait_foundation import invoke
from test_native_panic_syntax import unpack, GATE

CHECK = '@panic-check'
CHECKED = 911
UNSUPPORTED = 912
NAMED_ERROR = 913

def check_capture_probe(command: Path):
    # Optional actual compiler-to-guest proof with the production backing.
    # Its root invokes real helper functions, not a second implementation.
    fixture=ROOT/'natk-core/tests/fixtures/native-panic-capture-identity.nk'
    modules=source_modules()
    assert modules[0][0]==''
    bundle=frame('',fixture.read_bytes())+b''.join(frame(name,path.read_bytes()) for name,path in modules[1:])
    with tempfile.TemporaryDirectory(prefix='natk-panic-capture-') as directory:
        wasm=Path(directory)/'capture.wasm'
        result=subprocess.run(['wasmtime','run',str(command.resolve())],input=bundle,capture_output=True,timeout=300)
        assert result.returncode==0 and not result.stderr and result.stdout.startswith(b'\x00asm'),result.stderr
        wasm.write_bytes(result.stdout)
        guest='''import fs from 'node:fs';import assert from 'node:assert/strict';
import {createBacking} from './playground/host.mjs';
const input=new TextEncoder().encode('x x y "{x} {y} {x}"');
const host=createBacking(input);
const module=new WebAssembly.Module(fs.readFileSync(process.argv[1]));
const instance=new WebAssembly.Instance(module,host.imports);
assert.equal(instance.exports._start(),42n);
assert.equal(host.finish().wasm,null);
'''
        subprocess.run(['node','--input-type=module','-e',guest,str(wasm)],cwd=ROOT,check=True,timeout=30)
    print('PASS actual capture identity, shadowing, dedup, first-reference span, scratch prefix; no artifact')

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command', type=Path)
    parser.add_argument('--capture-probe', action='store_true', help='also compile/run direct capture helper (one extra guest compilation)')
    args=parser.parse_args()
    command=args.command
    positive=[
        ('static','fn main()->u64{let index:u64=7;panic "Index {index}";}',()),
        ('empty','fn main()->u64{panic "";}',()),
        ('mixed','fn f(flag:bool)->u64{if flag{panic "bad {flag}";}return 42;}fn main()->u64{return f(false);}',()),
        ('both','fn f(flag:bool)->u64{if flag{panic "yes";}else{panic "no";}}fn main()->u64{return f(false);}',()),
        ('shadow','fn main()->u64{let x:u64=3;{let x:bool=true;panic "inner {x} {x}";}}',()),
        ('unicode','fn main()->u64{let 状態:bool=true;panic "状態 {状態}";}',()),
        ('enum','enum Flag{A,B}fn main()->u64{let x:Flag=Flag::A;panic "flag {x}";}',()),
        ('match','enum Flag{A,B}fn f(x:Flag)->u64{match x{Flag::A=>{panic "a";},Flag::B=>{return 42;},}}fn main()->u64{return f(Flag::B);}',()),
        ('long','fn main()->u64{panic "static long template without guest string representation";}',()),
        ('linked','use other::f;fn main()->u64{return f(true);}',(('other','pub fn f(x:bool)->u64{panic "linked {x}";}'),)),
    ]
    negative=[
        ('missing-name','fn main()->u64{panic "bad {missing}";}',204,'missing',()),
        ('shadowed-str','fn main()->u64{let x:u64=1;{let x:str16="x";panic "{x}";}}',205,'x',()),
        ('string','fn main()->u64{let x:str16="x";panic "{x}";}',205,'x',()),
        ('product','#[copy]struct S{v:u64}fn main()->u64{let x=S{v:1};panic "{x}";}',205,'x',()),
        ('payload-enum','enum S{A(u64),B}fn main()->u64{let x=S::B;panic "{x}";}',205,'x',()),
        # Native's existing signature contract borrows only supported
        # nonCopy layouts; do not weaken it to manufacture a Copy loan.
        ('copy-borrow-unsupported','fn f(x:&u64)->u64{panic "{x}";}fn main()->u64{return 42;}',152,'&u64',()),
        ('borrow-capture','#[noncopy]enum Owner{Held(u64),Empty}fn f(x:&Owner)->u64{panic "{x}";}fn main()->u64{return 42;}',205,'x',()),
        ('borrow-live','#[noncopy]enum Owner{Held(u64),Empty}fn f(x:&Owner)->u64{panic "x";}fn main()->u64{return 42;}',206,'panic "x";',()),
        ('owner-live','#[noncopy]enum Owner{Held(u64),Empty}fn main()->u64{let x=Owner::Held(1);panic "x";}',206,'panic "x";',()),
        ('named','fn main()->u64{let x:u64=1;panic x;}',NAMED_ERROR,'x',()),
        ('grouped','fn main()->u64{panic ("x");}',NAMED_ERROR,'("x")',()),
        ('following','fn main()->u64{panic "x";return false;}',301,'return false;',()),
        ('bad-branch','fn main()->u64{if true{panic "yes";}else{panic "{unknown}";}}',204,'unknown',()),
        ('invalid-linked','fn main()->u64{return 42;}',204,'missing',(('other','pub fn f()->u64{panic "{missing}";}'),)),
        ('generic','fn f<T>(x:T){panic "x";}fn main()->u64{return 42;}',UNSUPPORTED,None,()),
        ('associated','#[copy]struct S{v:u64}impl S{fn f(x:S)->u64{panic "x";}}fn main()->u64{return 42;}',UNSUPPORTED,None,()),
        ('async','async fn f()->u64{panic "x";}fn main()->u64{return 42;}',UNSUPPORTED,None,()),
        ('host','extern fn host()->u64;fn main()->u64{panic "x";}',UNSUPPORTED,None,()),
        ('region','''fn f<'a>(x:u64 @ id<'a>)->u64{panic "x";}fn main()->u64{return 42;}''',UNSUPPORTED,None,()),
        ('malformed','fn main()->u64{panic "{ x}";}',112,' x',()),
        ('top-level-unvisited','panic "top";fn main()->u64{panic "x";}',UNSUPPORTED,None,()),
        ('unrelated-invalid-body','fn bad()->u64{return false;}fn main()->u64{panic "x";}',301,'return false;',()),
        ('function-optimization-proof','#[require(computation)]fn main()->u64{panic "x";}',UNSUPPORTED,None,()),
        ('no-site','fn main()->u64{return 42;}',UNSUPPORTED,None,()),
    ]
    for name,source,modules in positive:
        got=unpack(invoke(command,CHECK,source,modules),CHECK,source,modules)
        assert got==(CHECKED,''),(name,got)
        ordinary=unpack(invoke(command,'@core-release',source,modules),'@core-release',source,modules)
        assert ordinary[0]==GATE,(name,ordinary)
        print('PASS source only',name,'coverage',CHECKED,'ordinary refusal',GATE,flush=True)
    for name,source,code,span,modules in negative:
        got=unpack(invoke(command,CHECK,source,modules),CHECK,source,modules)
        assert got[0]!=CHECKED,(name,got)
        if code is not None: assert got[0]==code,(name,got,code)
        if span is not None: assert got[1]==span,(name,got,span)
        print('PASS rejected',name,got,flush=True)
    if args.capture_probe: check_capture_probe(command)
    print('Native bounded static panic source-only checks GREEN')

if __name__=='__main__':
    main()

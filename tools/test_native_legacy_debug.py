#!/usr/bin/env python3
"""Actual Native synchronous Input/Storage Debug, strict loader and run."""
from pathlib import Path
import argparse
import subprocess
import tempfile
from test_native_trait_foundation import ROOT, invoke

INPUT=('std::io::input',(ROOT/'library/std/io/input.nk').read_text())
WORDS=('alloc::words',(ROOT/'library/alloc/words.nk').read_text())
PUBLISH=('alloc::publish',(ROOT/'library/alloc/publish.nk').read_text())
DIAG=('alloc::diagnostics',(ROOT/'library/alloc/diagnostics.nk').read_text())
IN_SOURCE='''use std::io::input::Open;use std::io::input::acquire;use std::io::input::release;use std::io::input::length;
fn main()->u64{match acquire(){Open::Ok(s)=>{let n:u64=length(&s);release(s);return n+(20+20);},Open::Err(e)=>{return e;},}}'''
STORE_PRE='''use alloc::words::Provider;use alloc::words::ProviderResult;use alloc::words::Block;use alloc::words::BlockResult;use alloc::words::Closing;use alloc::words::Status;use alloc::words::Word;use alloc::words::open;use alloc::words::finish;use alloc::words::allocate;use alloc::words::close;use alloc::words::push;use alloc::words::get;
fn settle(p:Provider)->u64{match finish(p){Closing::Closed=>{return 0;},Closing::Busy(p)=>{return settle(p);},}}
fn work(p:&Provider,n:u64)->u64{match allocate(&p,1){BlockResult::Ok(b)=>{let mut owner=b;match push(&mut owner,n){Status::Ok=>{},Status::Err(e)=>{close(owner);return e;},}let v:Word=get(&owner,0);close(owner);match v{Word::Ok(x)=>{return x;},Word::Err(e)=>{return e;},}},BlockResult::Err(e)=>{return e;},}}'''
STORE=STORE_PRE+'''fn main()->u64{match open(){ProviderResult::Ok(p)=>{let n:u64=work(&p,20+22);return n+settle(p);},ProviderResult::Err(e)=>{return e;},}}'''
COMBINED=STORE_PRE+IN_SOURCE.split('fn main()')[0]+'''fn input()->u64{match acquire(){Open::Ok(s)=>{let n:u64=length(&s);release(s);return n;},Open::Err(e)=>{return e;},}}fn main()->u64{let n:u64=input()+(20+20);match open(){ProviderResult::Ok(p)=>{let v:u64=work(&p,n);return v+settle(p);},ProviderResult::Err(e)=>{return e;},}}'''

def strict(runner,artifact,input_file,arena):
    args=[str(runner),'--run-wasm',str(artifact)]
    if input_file is not None: args+=['--input-file',str(input_file)]
    if arena is not None: args+=['--arena-words',str(arena)]
    return subprocess.run(args,capture_output=True,text=True,timeout=60)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command',type=Path)
    parser.add_argument('--runner',type=Path,required=True)
    parser.add_argument('--baseline',type=Path,help='optional previous verified native command for exact release/refusal parity')
    parser.add_argument('--omitted-wasi',action='append',choices=('p1','p2','p3'),default=[],help='exact restricted artifact composition, omitted targets refuse before signature seal')
    args=parser.parse_args()
    cases=[('input',IN_SOURCE,(INPUT,),True,None),('storage',STORE,(WORDS,),False,16),('combined',COMBINED,(INPUT,WORDS),True,16)]
    with tempfile.TemporaryDirectory(prefix='natk-native-legacy-debug-') as temp:
        directory=Path(temp);data=directory/'input';data.write_bytes(b'xy')
        for label,source,modules,has_input,arena in cases:
            release=invoke(args.command,'@core-release',source,modules)
            default=invoke(args.command,'',source,modules)
            assert release.returncode==default.returncode==0 and release.stdout==default.stdout and not release.stderr and not default.stderr,(label,'release/default')
            if args.baseline:
                prior=invoke(args.baseline,'@core-release',source,modules)
                assert prior.returncode==0 and not prior.stderr and prior.stdout==release.stdout,(label,'prior release bytes')
            debug=invoke(args.command,'@core-debug',source,modules)
            assert debug.returncode==0 and debug.stdout and not debug.stderr,(label,'Native Debug',debug.returncode,debug.stderr)
            assert debug.stdout!=release.stdout,(label,'Debug was not physically distinct')
            counts=[]
            for profile,result in [('release',release),('debug',debug)]:
                path=directory/(label+'-'+profile+'.wasm');path.write_bytes(result.stdout)
                subprocess.run(['wasm-tools','validate','--features=wasm1,multi-value',str(path)],check=True)
                wat=subprocess.check_output(['wasm-tools','print',str(path)],text=True)
                assert all(s not in wat for s in ('(memory ','(table ','(global ','call_indirect','natk.output.v1','natk.diag.v1')),(label,profile)
                assert ('natk.input.v1' in wat)==has_input and ('natk.storage.v1' in wat)==(arena is not None),(label,profile,wat)
                counts.append(wat.count('i64.add'))
                run=strict(args.runner,path,data if has_input else None,arena)
                assert run.returncode==0 and run.stdout.strip()=='42',(label,profile,run.returncode,run.stdout,run.stderr)
                if arena is not None:
                    denied=strict(args.runner,path,data if has_input else None,None)
                    assert denied.returncode!=0,(label,profile,'missing storage authority')
                if has_input:
                    denied=strict(args.runner,path,None,arena)
                    assert denied.returncode!=0,(label,profile,'missing input authority')
            assert counts[1]>counts[0],(label,'Debug did not retain source arithmetic',counts)
            print('PASS',label,'actual strict loader/runtime 42, release/debug arithmetic',counts,flush=True)
        # Host publishing remains a distinct, unapproved Debug capability.
        excluded=[('publish',STORE,(WORDS,PUBLISH)),('report',COMBINED,(INPUT,WORDS,PUBLISH,DIAG)),('async',STORE+'async fn unused()->u64{return 42;}',(WORDS,))]
        for label,source,modules in excluded:
            r=invoke(args.command,'@core-debug',source,modules)
            assert r.returncode!=0 and not r.stdout and r.stderr==b'108\n',(label,r.returncode,r.stderr)
            print('PASS',label,'excluded108/no artifact')
        for marker,code in [('@wasi-p1-debug',156),('@wasi-p2-debug',156),('@wasi-p3-debug',156),('@web-stack-dbg',108),('@web-callback-dbg',108),('@web-stack',107),('@web-callback',107)]:
            omitted=any(marker=='@wasi-'+target+'-debug' for target in args.omitted_wasi)
            if omitted: code=108
            r=invoke(args.command,marker,STORE,(WORDS,))
            assert r.returncode!=0 and not r.stdout and int(r.stderr.strip())&1023==code,(marker,r.returncode,r.stderr)
            if args.baseline and not omitted:
                prior=invoke(args.baseline,marker,STORE,(WORDS,))
                assert prior.returncode!=0 and not prior.stdout and prior.stderr==r.stderr,(marker,'prior exact refusal')
            print('PASS',marker,'excluded',code,'no artifact')
        for label,source,mods in [('hard-proof',STORE.replace('fn main()', '#[require(computation)]fn main()'),(WORDS,)),('checked-hard-proof',STORE.replace('fn main()', '#[require(overflow_check)]fn main()'),(WORDS,)),('statement-proof',STORE.replace('let n:u64=work', '#[require(computation)]let n:u64=work'),(WORDS,)),('owner-leak',STORE_PRE+'fn main()->u64{match open(){ProviderResult::Ok(p)=>{return 42;},ProviderResult::Err(e)=>{return e;},}}',(WORDS,)),('forged-host',STORE,(('alloc::words',WORDS[1].replace('extern fn get_host(b:&Block,index:u64)->Word;','extern fn get_host(b:&mut Block,index:u64)->Word;')),))]:
            r=invoke(args.command,'@core-debug',source,mods)
            assert r.returncode!=0 and not r.stdout,(label,r.returncode,r.stderr)
            assert int(r.stderr.strip())&1023!=108,(label,'ordinary Debug must reach actual source/proof rejection',r.stderr)
            print('PASS',label,'rejected',int(r.stderr.strip())&1023,'no artifact')
    print('NATIVE_LEGACY_SYNC_DEBUG_GREEN')

if __name__=='__main__': main()

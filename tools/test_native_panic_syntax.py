#!/usr/bin/env python3
"""Actual Native P1 syntax/artifact-admission cases; no source-check success."""
from pathlib import Path
import argparse
import subprocess
import tempfile
from test_native_trait_foundation import frame, invoke

GATE = 910
SYNTAX = 112
MASK = (1 << 27) - 1

def unpack(result, marker, source, modules=()):
    bundle = frame(marker, source) + b"".join(frame(n,s) for n,s in modules)
    assert result.returncode != 0 and not result.stdout, (result.returncode, len(result.stdout), result.stderr)
    code = int(result.stderr.strip())
    start = (code >> 10) & MASK
    end = (code >> 37) & MASK
    assert 0 <= start <= end <= len(bundle), (start,end,len(bundle))
    return code & 1023, bundle[start:end].decode()

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("command", type=Path)
    p.add_argument("--baseline", type=Path, help="optional actual previous compiler for ordinary byte parity")
    args = p.parse_args()
    command = args.command
    # The expected statement span includes the keyword, exact operand and
    # semicolon, but never surrounding whitespace or adjacent statements.
    literal = 'panic "Index {index}";'
    valid = [
        ('static', 'fn main()->u64{let index:u64=7;' + literal + '}', literal, ()),
        ('mixed', 'fn main()->u64{let index:u64=7;if index>3{' + literal + '}return 42;}', literal, ()),
        ('unicode', 'fn main()->u64{let 状態:bool=true;panic "状態 {状態}";}', 'panic "状態 {状態}";', ()),
        ('repeated-braces', 'fn main()->u64{let x:u64=1;panic "{{ {x} }} {x}";}', 'panic "{{ {x} }} {x}";', ()),
        ('escape', r'fn main()->u64{panic "\u{7b}\n\r\t\0\\\"";}', r'panic "\u{7b}\n\r\t\0\\\"";', ()),
        ('long-literal', 'fn main()->u64{panic "'+'a'*120+'";}', 'panic "'+'a'*120+'";', ()),
        ('typed-operand', 'fn main()->u64{let e:u64=7;panic e;}', 'panic e;', ()),
        ('grouped-string', 'fn main()->u64{panic ("not a template");}', 'panic ("not a template");', ()),
        ('linked-unused-generic', 'fn main()->u64{return 42;}', literal,
          (('other','pub fn ignored<T>(x:T){let index:u64=1;'+literal+'}'),)),
        ('root-unused-generic', 'fn ignored<T>(x:T){let index:u64=1;'+literal+'}fn main()->u64{return 42;}', literal, ()),
        ('associated', '#[copy]struct S{value:u64}impl S{fn f(x:S)->u64{panic "x";}}fn main()->u64{return 42;}', 'panic "x";', ()),
        ('attributed', 'fn main()->u64{#[expect(computation)]panic "x";}', 'panic "x";', ()),
    ]
    invalid = [
        ('opening', 'fn main()->u64{panic "bad {";}', '{'),
        ('closing', 'fn main()->u64{panic "bad }";}', '}'),
        ('empty', 'fn main()->u64{panic "{}";}', '{}'),
        ('keyword', 'fn main()->u64{panic "{return}";}', 'return'),
        ('reserved-keyword', 'fn main()->u64{panic "{panic}";}', 'panic'),
        ('whitespace', 'fn main()->u64{panic "{ x}";}', ' x'),
        ('compound', 'fn main()->u64{panic "{x.y}";}', 'x.y'),
        ('escape', r'fn main()->u64{panic "\q";}', r'\q'),
        ('escape-unicode-scalar', r'fn main()->u64{panic "\u{D800}";}', r'\u{D800}'),
        ('escape-unicode-braces', r'fn main()->u64{panic "\u1234";}', r'\u'),
        ('empty-operand', 'fn main()->u64{panic();}', '()'),
        ('missing-operand', 'fn main()->u64{panic;}', ';'),
        ('missing-semi', 'fn main()->u64{panic "x"}', '}'),
        ('reserved-name', 'fn panic()->u64{return 42;}fn main()->u64{return panic();}', 'panic'),
    ]
    for marker in ('','@core-release','@core-debug','@web-stack','@web-stack-dbg','@web-callback','@web-callback-dbg','@wasi-p1','@wasi-p1-debug','@wasi-p2','@wasi-p2-debug','@wasi-p3','@wasi-p3-debug'):
        for name,source,span,mods in valid:
            got=unpack(invoke(command,marker,source,mods),marker,source,mods)
            assert got == (GATE,span), (marker,name,got,(GATE,span))
            print('PASS',marker,name,'gate',GATE,repr(span),flush=True)
    # An unauthorized private marker still fails its original contract gate
    # BEFORE source lowering; exact authorized backing reaches P1 admission.
    root=Path(__file__).resolve().parents[1]
    base=('alloc::typed',(root/'library/alloc/typed.nk').read_text())
    owner=('alloc::typed::test_owner',(root/'library/alloc/typed_test_owner.nk').read_text())
    member=('alloc::typed::test_member',(root/'library/alloc/typed_test_member.nk').read_text())
    for marker,backing in (('@typed-copy',(base,)),('@typed-copy-dbg',(base,)),('@typed-owner',(base,owner)),('@typed-owner-dbg',(base,owner)),('@typed-member',(base,member)),('@typed-member-dbg',(base,member))):
        name,source,span,_=valid[0]
        denied=unpack(invoke(command,marker,source),marker,source)
        assert denied==(114,''),(marker,denied)
        actual=unpack(invoke(command,marker,source,backing),marker,source,backing)
        assert actual==(GATE,span),(marker,actual)
        print('PASS private authorization',marker,'then gate',GATE,flush=True)
    for name,source,span in invalid:
        got=unpack(invoke(command,'@core-release',source),'@core-release',source)
        assert got == (SYNTAX,span), (name,got,(SYNTAX,span))
        print('PASS malformed',name,repr(span),flush=True)
    # The lexical/parser error in an unused linked module is not masked by
    # the artifact gate or generic specialization.
    linked_src='fn main()->u64{return 42;}'
    mods=(('other','pub fn unused<T>(x:T){panic "{ x}";}'),)
    assert unpack(invoke(command,'@core-release',linked_src,mods),'@core-release',linked_src,mods)==(SYNTAX,' x')
    print('PASS linked malformed exact span',flush=True)
    # Exact non-keywords in comments, strings and identifiers are unaffected.
    for source in ('fn main()->u64{return 42;}',
        '/* panic "{x}"; */fn panic_value()->u64{return 42;}fn main()->u64{return panic_value();}',
        'fn main()->u64{let text:str16="panic";if text.byte_len==5{return 42;}return 0;}'):
        result=invoke(command,'@core-release',source)
        assert result.returncode==0 and result.stdout and not result.stderr
        if args.baseline:
            before=invoke(args.baseline,'@core-release',source)
            assert before.returncode==0 and before.stdout==result.stdout and not before.stderr
        with tempfile.TemporaryDirectory(prefix="natk-panic-control-") as directory:
            artifact=Path(directory)/"control.wasm"
            artifact.write_bytes(result.stdout)
            subprocess.run(['wasm-tools','validate','--features=wasm1,multi-value',str(artifact)],check=True)
            value=subprocess.run(['wasmtime','run','--invoke','_start',str(artifact)],capture_output=True,text=True,check=True)
            assert value.stdout.strip()=='42',value
        print('PASS ordinary',len(result.stdout),'value 42',flush=True)
    print('Native static panic syntax and no-artifact admission GREEN',flush=True)

if __name__ == '__main__':
    main()

#!/usr/bin/env python3
"""Generate the static runtime adapter source used by the Natk P1 backend.

This is a build-time maintainer tool, never run by a native user compilation.
The only inputs are reviewed runtime/wasi/p1 WAT fragments. Impossible marker
operands distinguish the native compiler's source-defined constants, while the
policy body is replaced whole by the ordinary Natk body emitter. Generated
read-only checks independently walk the actual final emitted bytes.
Requires wasm-tools; use --check to verify checked-in generated source.
"""
from __future__ import annotations
import argparse
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
RUNTIME = ROOT / "runtime/wasi/p1"
OUTPUT = ROOT / "bootstrap/wasi_adapter_p1.nk"
MARKERS = {
    b"\x42\xe9\x07": ("len", 66),
    b"\x41\xe9\x07": ("len", 65),
    b"\x41\xea\x07": ("ok", 65),
    b"\x41\xeb\x07": ("err", 65),
    b"\x41\xec\x07": ("path_len", 65),
}


def skeleton(file: bool, directory: Path) -> bytes:
    substitutions = {
        "DATA": "x", "LEN": "1001", "OK": "1002",
        "ERR": "1003", "PATH_LEN": "1004",
        "POLICY": "(func $policy (param i64 i64) (result i64) (i64.const 1005))",
        "P1_LOCALS": "(local $requested i64)",
        "P1_COUNT": "(i32.wrap_i64 (local.get $requested))",
        "P1_NEXT": (RUNTIME / "write_next.wat").read_text(),
        "P1_FILE_IMPORTS": (RUNTIME / "file_imports.wat").read_text() if file else "",
        "P1_FILE_DATA": '(data (i32.const 128) "y")' if file else "",
        "P1_ENTRY": (RUNTIME / "file_entry.wat").read_text() if file else "",
        "P1_RESULT": "(local.get $failed)" if file else "(call $write-all (i32.const 1))",
    }
    source = (RUNTIME / "command.wat").read_text()
    while "{{" in source:
        source = re.sub(r"\{\{([^{}]+)\}\}", lambda m: substitutions[m.group(1)], source)
    wat = directory / "adapter.wat"
    binary = directory / "adapter.wasm"
    wat.write_text(source)
    subprocess.run(["wasm-tools", "parse", str(wat), "-o", str(binary)], check=True)
    subprocess.run(["wasm-tools", "validate", str(binary)], check=True)
    return binary.read_bytes()


def leb(data: bytes, pos: int) -> tuple[int, int]:
    value = shift = 0
    while True:
        byte = data[pos]
        pos += 1
        value |= (byte & 127) << shift
        if byte < 128:
            return value, pos
        shift += 7


def sections(data: bytes):
    pos = 8
    while pos < len(data):
        kind = data[pos]
        count, start = leb(data, pos + 1)
        end = start + count
        yield kind, data[pos:end], data[start:end]
        pos = end
    assert pos == len(data)


def chunks(data: bytes) -> list[tuple[int, int]]:
    return [(int.from_bytes(data[i:i+8], "little"), len(data[i:i+8]))
            for i in range(0, len(data), 8)]


def split_body(body: bytes):
    """Only exact, independently counted marker operands are replaced."""
    parts: list[tuple[str, int, int]] = []
    last = pos = 0
    seen = []
    while pos < len(body):
        key = next((k for k in MARKERS if body.startswith(k, pos)), None)
        if key is None:
            pos += 1
            continue
        parts += [("static", v, n) for v, n in chunks(body[last:pos])]
        name, opcode = MARKERS[key]
        parts.append(("static", opcode, 1))
        parts.append((name, 0, 0))
        seen.append(name)
        pos += len(key)
        last = pos
    parts += [("static", v, n) for v, n in chunks(body[last:])]
    return parts, seen


def calls(parts):
    return [
        f"runtime_word(&mut out,{value},{count})" if name == "static"
        else f"sleb(&mut out,{name})"
        for name, value, count in parts
    ]


def checks(parts):
    return [
        f"p=check_word(&out,p,limit,{value},{count});" if name == "static"
        else f"p=check_word(&out,p,limit,{name},1);"
        for name, value, count in parts
    ]


def static_parts(data):
    return [("static", v, n) for v, n in chunks(data)]


def guard(expressions):
    return " && ".join(expressions) or "true"


HEADER = """// Generated from reviewed runtime/wasi/p1 WAT. Do not edit manually.
use alloc::words::Block;
use alloc::words::Word;
use alloc::words::get;
use alloc::words::length;
use bootstrap::wasm_writer::byte;
use bootstrap::wasm_writer::uleb;
use bootstrap::wasm_writer::sleb;
use bootstrap::wasm_writer::u32_patch_slot;
use bootstrap::wasm_writer::end_section;
use bootstrap::artifact_verify::verify_terminal_policy_body;

fn missing()->u64{return 18446744073709551615;}
fn runtime_word(out:&mut Block,word:u64,len:u64)->bool{
    let mut n:u64=0;while n<len{if !byte(&mut out,(word>>(n*8))&255){return false;}n=n+1;}return true;
}
fn byte_at(out:&Block,p:u64,limit:u64)->u64{
    if p>=limit{return missing();}
    match get(&out,p){Word::Ok(v)=>{if v<=255{return v;}return missing();},Word::Err(e)=>{return missing();},}
}
fn check_word(out:&Block,p:u64,limit:u64,value:u64,n:u64)->u64{
    if p==missing()||p>limit||n>limit-p{return missing();}
    let mut i:u64=0;while i<n{if byte_at(&out,p+i,limit)!=((value>>(i*8))&255){return missing();}i=i+1;}return p+n;
}
#[copy]
struct Slice{start:u64,end:u64}
fn no_slice()->Slice{return Slice{start:missing(),end:0};}
fn body(out:&Block,p:u64,limit:u64)->Slice{
    if p==missing()||p>=limit{return no_slice();}
    let mut i:u64=0;let mut v:u64=0;
    while i<5{
        let b:u64=byte_at(&out,p+i,limit);if b==missing()||(i==4&&(b&127)>15){return no_slice();}
        v=v|((b&127)<<(7*i));i=i+1;
        if b<128{let at:u64=p+i;if v>limit-at{return no_slice();}return Slice{start:at,end:at+v};}
    }
    return no_slice();
}
fn check_data(out:&Block,p:u64,limit:u64,offset:u64,len:u64,lo:u64,hi:u64)->u64{
    if len>16||p==missing(){return missing();}
    let mut q:u64=check_word(&out,p,limit,16640,2); // active, i32.const
    if offset==128{q=check_word(&out,q,limit,384,2);}else{q=check_word(&out,q,limit,0,1);}
    q=check_word(&out,q,limit,11,1);q=check_word(&out,q,limit,len,1);
    if q==missing()||q>limit||len>limit-q{return missing();}
    let first:u64=if len<8{len}else{8};
    q=check_word(&out,q,limit,lo,first);
    if len>8{q=check_word(&out,q,limit,hi,len-8);}
    return q;
}
"""
# Initial check_data uses ordinary explicit branch assignment instead of
# relying on future general if expressions in the native language.
HEADER = HEADER.replace("let first:u64=if len<8{len}else{8};",
                        "let mut first:u64=8;if len<8{first=len;}")


def variant(file: bool, data: bytes) -> str:
    name = "p1_file" if file else "p1_stdout"
    header = data[:8]
    code = None
    for kind, raw, content in sections(data):
        if kind in (1, 2, 3, 5, 7):
            header += raw
        elif kind == 10:
            code = content
        elif kind in (11, 0):
            pass
        else:
            raise ValueError(f"Unexpected runtime section {kind}")
    assert code is not None
    count, pos = leb(code, 0)
    bodies = []
    for _ in range(count):
        n, start = leb(code, pos)
        bodies.append(code[start:start+n])
        pos = start + n
    assert pos == len(code) and len(bodies) == 5
    assert bodies[1] == b"\x00\x42\xed\x07\x0b"
    result = [
        f"pub fn {name}_header(out:&mut Block)->bool{{return {guard(calls(static_parts(header)))};}}",
        f"fn {name}_check_header(out:&Block,limit:u64)->u64{{let mut p:u64=0;{''.join(checks(static_parts(header)))}return p;}}",
        f"pub fn {name}_before_policy(out:&mut Block)->bool{{return {guard([f'uleb(&mut out,{count})',f'uleb(&mut out,{len(bodies[0])})']+calls(static_parts(bodies[0])))};}}",
        f"fn {name}_check_wait(out:&Block,start:u64,limit:u64)->bool{{let mut p:u64=start;{''.join(checks(static_parts(bodies[0])))}return p==limit;}}",
    ]
    params = ",len:u64,ok:u64,err:u64" + (",path_len:u64" if file else "")
    emit_calls = []
    verify_calls = []
    for idx, index in enumerate((2, 3, 4)):
        parts, seen = split_body(bodies[index])
        expected = [["len", "len"], ["err", "ok"], ["path_len", "ok"] if file else ["ok"]][idx]
        assert seen == expected, (name, index, seen)
        fn = f"{name}_body_{index}"
        names = list(dict.fromkeys(seen))
        fparams = "," + ",".join(f"{s}:u64" for s in names)
        args = ",".join(names)
        result.append(
            f"fn {fn}(out:&mut Block{fparams})->bool{{let slot:u64=u32_patch_slot(&mut out);"
            f"return slot!=missing() && {guard(calls(parts))} && end_section(&mut out,slot);}}"
        )
        result.append(
            f"fn {fn}_check(out:&Block,start:u64,limit:u64{fparams})->bool{{let mut p:u64=start;"
            f"{''.join(checks(parts))}return p==limit;}}"
        )
        emit_calls.append(f"{fn}(&mut out,{args})")
        verify_calls.append(f"let b{index}:Slice=body(&out,next_at,code.end);"
                            f"if b{index}.start==missing()||!{fn}_check(&out,b{index}.start,b{index}.end,{args}){{return false;}}"
                            f"next_at=b{index}.end;")
    result.append(f"pub fn {name}_after_policy(out:&mut Block{params})->bool{{return {guard(emit_calls)};}}")
    data_params = ",path_len:u64,path_lo:u64,path_hi:u64" if file else ""
    count = 2 if file else 1
    file_check = "q=check_data(&out,q,data.end,128,path_len,path_lo,path_hi);" if file else ""
    result.append(
        f"pub fn {name}_verify(out:&Block,len:u64,lo:u64,hi:u64,ok:u64,err:u64{data_params})->bool{{"
        "if len>16||ok>1||err>1||ok==err{return false;}let limit:u64=length(&out);"
        f"let at:u64={name}_check_header(&out,limit);"
        "if at==missing()||byte_at(&out,at,limit)!=10{return false;}"
        "let code:Slice=body(&out,at+1,limit);if code.start==missing()||byte_at(&out,code.start,code.end)!=5{return false;}"
        "let wait:Slice=body(&out,code.start+1,code.end);"
        f"if wait.start==missing()||!{name}_check_wait(&out,wait.start,wait.end){{return false;}}"
        "let policy:Slice=body(&out,wait.end,code.end);"
        "if policy.start==missing()||!verify_terminal_policy_body(&out,policy.start,policy.end){return false;}"
        "let mut next_at:u64=policy.end;"
        + "".join(verify_calls)
        + "if next_at!=code.end||byte_at(&out,next_at,limit)!=11{return false;}"
        "let data:Slice=body(&out,next_at+1,limit);"
        f"if data.start==missing()||data.end!=limit||byte_at(&out,data.start,data.end)!={count}{{return false;}}"
        "let mut q:u64=check_data(&out,data.start+1,data.end,0,len,lo,hi);"
        + file_check + "return q==data.end;}"
    )
    return "\n\n".join(result)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temporary:
        path = Path(temporary)
        generated = HEADER + "\n\n" + "\n\n".join(variant(file, skeleton(file, path)) for file in (False, True)) + "\n"
    if args.check:
        if OUTPUT.read_text() != generated:
            raise SystemExit("P1 adapter is stale; regenerate with tools/generate_wasi_p1_adapter.py")
    else:
        OUTPUT.write_text(generated)


if __name__ == "__main__":
    main()

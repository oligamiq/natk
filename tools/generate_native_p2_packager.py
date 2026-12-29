#!/usr/bin/env python3
"""Generate native P2 packaging template from reviewed command WAT.
Runtime packager itself never invokes Python, WAT parser, or a Rust compiler.
"""
from __future__ import annotations
import argparse
from dataclasses import dataclass
from pathlib import Path
import re
import subprocess
import tempfile
from package_native_compiler_p2 import RUNTIME, sections, read_leb, leb, COMPONENT_MAGIC

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "tooling/native-p2-packager/template.nk"
# Distinct positive sized operands to make every occurrence auditable.
MARKERS = dict(PAGES=12345, META=23456789, ARENA=34567890, WORDS=4567890, SLOTS=23456, INPUT=12345678)


def sleb(n):
    out = bytearray()
    while n >= 64:
        out.append((n & 127) | 128)
        n >>= 7
    return bytes(out + bytes([n]))


@dataclass(frozen=True)
class Var:
    name: str
    signed: bool


@dataclass(frozen=True)
class Sized:
    parts: tuple


def size_expr(parts):
    static = sum(len(p) for p in parts if isinstance(p, bytes))
    dynamic = []
    for p in parts:
        if isinstance(p, Var):
            dynamic.append(f"{'signed' if p.signed else 'unsigned'}_size(c.{p.name.lower()})")
        elif isinstance(p, Sized):
            n = size_expr(p.parts)
            dynamic += [f"unsigned_size({n})", f"({n})"]
    return "+".join([str(static), *dynamic])


def encode(parts, config):
    out = bytearray()
    for p in parts:
        if isinstance(p, bytes):
            out.extend(p)
        elif isinstance(p, Var):
            out.extend((sleb if p.signed else leb)(config[p.name]))
        else:
            content = encode(p.parts, config)
            out.extend(leb(len(content)) + content)
    return bytes(out)


def split(data, patterns, seen):
    parts = []
    last = pos = 0
    while pos < len(data):
        found = next((k for k in patterns if data.startswith(k, pos)), None)
        if found is None:
            pos += 1
            continue
        prefix, var = patterns[found]
        parts += [data[last:pos] + prefix, var]
        seen[var.name] = seen.get(var.name, 0) + 1
        pos += len(found)
        last = pos
    parts.append(data[last:])
    return tuple(parts)


def skeleton(values):
    values = dict(values, STORAGE=(RUNTIME / "storage.wat").read_text(), TRANSPORT=(RUNTIME / "transport.wat").read_text())
    wat = (RUNTIME / "command.wat").read_text()
    while "{{" in wat:
        wat = re.sub(r"\{\{([A-Z]+)\}\}", lambda m: str(values[m[1]]), wat)
    with tempfile.TemporaryDirectory() as d:
        src, out = Path(d) / "command.wat", Path(d) / "command.wasm"
        src.write_text(wat)
        subprocess.run(["wasm-tools", "parse", str(src), "-o", str(out)], check=True)
        return out.read_bytes()


def template(data):
    assert data[:8] == COMPONENT_MAGIC
    before = [data[:8]]
    after = []
    modules = 0
    seen = {}
    page_pattern = {leb(MARKERS["PAGES"]): (b"", Var("PAGES", False))}
    const_patterns = {b"\x41" + sleb(v): (b"\x41", Var(k, True)) for k, v in MARKERS.items() if k != "PAGES"}
    for tag, raw, payload in sections(data):
        if tag != 1:
            (before if modules < 3 else after).append(raw)
            continue
        modules += 1
        if modules == 3:
            continue  # compile-time placeholder replaced by exact raw input
        if modules == 4:
            after.append(raw)
            continue
        assert payload[:8] == b"\0asm\1\0\0\0"
        module = [payload[:8]]
        for kind, section_raw, contents in sections(payload):
            if (modules, kind) in ((1, 5), (2, 2)):
                parts = split(contents, page_pattern, seen)
                module += [bytes([kind]), Sized(parts)]
            elif modules == 2 and kind == 10:
                count, pos = read_leb(contents, 0)
                bodies = [contents[:pos]]
                for _ in range(count):
                    size, start = read_leb(contents, pos)
                    end = start + size
                    parts = split(contents[start:end], const_patterns, seen)
                    if any(isinstance(p, Var) for p in parts):
                        bodies.append(Sized(parts))
                    else:
                        bodies.append(contents[pos:end])
                    pos = end
                assert pos == len(contents)
                module += [bytes([kind]), Sized(tuple(bodies))]
            else:
                module.append(section_raw)
        before += [bytes([tag]), Sized(tuple(module))]
    assert modules == 4
    # Independently count exact WAT textual marker occurrences. cap PAGES
    # are two limits in each of memory/adapter modules, never code constants.
    count = {}
    for name in ("command", "storage", "transport"):
        for key in re.findall(r"\{\{([A-Z]+)\}\}", (RUNTIME / (name + ".wat")).read_text()):
            if key in MARKERS:
                count[key] = count.get(key, 0) + 1
    assert seen == count, (seen, count)
    return tuple(before), tuple(after)


def config(input_bytes, words, slots):
    meta = (8192 + input_bytes + 31) & ~31
    arena = meta + slots * 32
    pages = (arena + words * 8 + 65535) // 65536
    return dict(INPUT=input_bytes, WORDS=words, SLOTS=slots, META=meta, ARENA=arena, PAGES=pages)


def verify_template(before, after):
    # Exact independent byte comparison with wasm-tools' WAT serializer for
    # several sizes crossing both signed and unsigned LEB width boundaries.
    for limits in ((1, 1, 1), (63, 63, 63), (64, 64, 64), (127, 128, 128), (4096, 131072, 32), (2097152, 8388608, 64), (67108864, 8388608, 65536)):
        v = config(*limits)
        data = skeleton(v)
        modules = 0
        raw_before, raw_after = [], []
        for tag, raw, _ in sections(data):
            if tag == 1:
                modules += 1
                if modules == 3:
                    continue
            (raw_before if modules < 3 else raw_after).append(raw)
        assert encode(before, v) == data[:8] + b"".join(raw_before), limits
        assert encode(after, v) == b"".join(raw_after), limits


def emit_calls(parts):
    calls = []
    for p in parts:
        if isinstance(p, bytes):
            for i in range(0, len(p), 8):
                b = p[i:i+8]
                calls.append(f"runtime_word(&mut out,{int.from_bytes(b, 'little')},{len(b)})")
        elif isinstance(p, Var):
            calls.append(f"{'sleb' if p.signed else 'uleb'}(&mut out,c.{p.name.lower()})")
        else:
            calls.append(f"uleb(&mut out,{size_expr(p.parts)})")
            calls.extend(emit_calls(p.parts))
    return calls


def generate(before, after):
    text = ["""// Generated by tools/generate_native_p2_packager.py from reviewed WAT.
// All cap-dependent values and enclosing lengths use minimal LEB encoding.
use alloc::words::Block;
use bootstrap::wasm_writer::uleb;
use bootstrap::wasm_writer::sleb;
use bootstrap::wasi_adapter_support::runtime_word;
#[copy]
pub struct Caps{pub input:u64,pub words:u64,pub slots:u64,pub meta:u64,pub arena:u64,pub pages:u64}
fn unsigned_size(n:u64)->u64{let mut v:u64=n;let mut k:u64=1;while v>=128{v=v>>7;k=k+1;}return k;}
fn signed_size(n:u64)->u64{let mut v:u64=n;let mut k:u64=1;while v>=64{v=v>>7;k=k+1;}return k;}
"""]
    for name, parts in (("before", before), ("after", after)):
        calls = emit_calls(parts)
        names = []
        for i in range(0, len(calls), 20):
            fn = f"{name}_{i//20}"
            names.append(fn + "(&mut out,c)")
            text.append(f"fn {fn}(out:&mut Block,c:Caps)->bool{{return " + "&&".join(calls[i:i+20]) + ";}\n")
        text.append(f"pub fn {name}(out:&mut Block,c:Caps)->bool{{return " + "&&".join(names) + ";}\n")
    text.append(f"pub fn wrapper_bytes(c:Caps,raw:u64)->u64{{return {size_expr(before)}+1+unsigned_size(raw)+raw+{size_expr(after)};}}\n")
    return "".join(text)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--check", action="store_true")
    a = p.parse_args()
    before, after = template(skeleton(MARKERS))
    verify_template(before, after)
    text = generate(before, after)
    if a.check:
        assert OUTPUT.read_text() == text, "generated template out of date"
    else:
        OUTPUT.write_text(text)
    print("Native P2 template exact reference bytes at seven configurations")


if __name__ == "__main__":
    main()

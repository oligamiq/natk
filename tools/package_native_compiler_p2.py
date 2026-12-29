#!/usr/bin/env python3
"""Package a trusted native Core compiler with an explicit bounded WASI P2 adapter."""
from __future__ import annotations
import argparse
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent.parent
RUNTIME = ROOT / "runtime/native-compiler-p2"
CORE_MAGIC = b"\0asm\1\0\0\0"
COMPONENT_MAGIC = b"\0asm\x0d\0\1\0"
ABI = {("natk.input.v1", n) for n in ("input_open", "input_len", "input_byte", "input_close")} | {
    ("natk.storage.v1", n) for n in ("provider_open", "block_alloc", "block_len", "block_get", "block_push", "block_set", "block_truncate", "block_close", "provider_close")
} | {("natk.output.v1", "block_publish"), ("natk.diag.v1", "block_report")}


def read_leb(data, pos):
    value = 0
    for shift in range(0, 35, 7):
        b = data[pos]
        pos += 1
        value |= (b & 127) << shift
        if not b & 128 and value <= 0xffffffff:
            return value, pos
    raise ValueError("invalid u32 LEB")


def leb(n):
    out = bytearray()
    while n >= 128:
        out.append((n & 127) | 128)
        n >>= 7
    return bytes(out + bytes([n]))


def sections(data):
    pos = 8
    while pos < len(data):
        start = pos
        tag = data[pos]
        size, pos = read_leb(data, pos + 1)
        end = pos + size
        if end > len(data):
            raise ValueError("truncated Wasm section")
        yield tag, data[start:end], data[pos:end]
        pos = end


def name(data, pos):
    size, start = read_leb(data, pos)
    end = start + size
    if end > len(data):
        raise ValueError("truncated Wasm name")
    return data[start:end].decode(), end


def check_core(binary):
    # wasm-tools validates types/operators; restrict contract and memoryless
    # sections here, then component validation checks exact function types.
    if binary[:8] != CORE_MAGIC:
        raise ValueError("compiler must be a Core module")
    imports = []
    exports = []
    for tag, _, data in sections(binary):
        if tag not in (1, 2, 3, 7, 10):
            raise ValueError(f"compiler is not the strict memoryless module (section {tag})")
        if tag == 2:
            count, pos = read_leb(data, 0)
            for _ in range(count):
                module, pos = name(data, pos)
                field, pos = name(data, pos)
                if data[pos] != 0:
                    raise ValueError("compiler must import functions only")
                _, pos = read_leb(data, pos + 1)
                imports.append((module, field))
            if pos != len(data):
                raise ValueError("trailing import data")
        if tag == 7:
            count, pos = read_leb(data, 0)
            for _ in range(count):
                field, pos = name(data, pos)
                kind = data[pos]
                _, pos = read_leb(data, pos + 1)
                exports.append((field, kind))
            if pos != len(data):
                raise ValueError("trailing export data")
    if set(imports) != ABI or len(imports) != len(ABI) or exports != [("_start", 0)]:
        raise ValueError("compiler backing ABI does not match native compiler contract")


def embed_compiler(component, binary):
    if component[:8] != COMPONENT_MAGIC:
        raise ValueError("not a component")
    out = bytearray(component[:8])
    index = 0
    for tag, raw, _ in sections(component):
        if tag == 1:
            index += 1
        # Replace the exact third Core module: memory, adapter, compiler,
        # command. This preserves even the compiler's nonminimal LEB bytes.
        out.extend(bytes([1]) + leb(len(binary)) + binary if tag == 1 and index == 3 else raw)
    if index != 4:
        raise ValueError("unexpected component module layout")
    return bytes(out)


def bounded(maximum):
    def parse(value):
        n = int(value)
        if not 1 <= n <= maximum:
            raise argparse.ArgumentTypeError(f"must be 1..{maximum}")
        return n
    return parse


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("compiler", type=Path, help="trusted, verified native compiler Core artifact")
    p.add_argument("output", type=Path)
    p.add_argument("--input-bytes", required=True, type=bounded(64 * 1024 * 1024))
    p.add_argument("--arena-words", required=True, type=bounded(8 * 1024 * 1024))
    p.add_argument("--block-slots", required=True, type=bounded(65536))
    a = p.parse_args()
    if a.output.exists():
        p.error("output already exists")
    subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value", str(a.compiler)], check=True)
    binary = a.compiler.read_bytes()
    try:
        check_core(binary)
    except ValueError as e:
        p.error(str(e))
    # Explicit fixed adapter memory. Separate input, slot and arena bounds,
    # plus 8192-byte transfer scratch and page/alignment padding.
    meta = (8192 + a.input_bytes + 31) & ~31
    arena = meta + a.block_slots * 32
    pages = (arena + a.arena_words * 8 + 65535) // 65536
    values = {"META": meta, "ARENA": arena, "PAGES": pages, "WORDS": a.arena_words,
              "SLOTS": a.block_slots, "INPUT": a.input_bytes,
              "STORAGE": (RUNTIME / "storage.wat").read_text(),
              "TRANSPORT": (RUNTIME / "transport.wat").read_text()}
    wat = (RUNTIME / "command.wat").read_text()
    while "{{" in wat:
        wat = re.sub(r"\{\{([A-Z]+)\}\}", lambda m: str(values[m[1]]), wat)
    with tempfile.TemporaryDirectory() as d:
        source = Path(d) / "command.wat"
        output = Path(d) / "command.wasm"
        source.write_text(wat)
        subprocess.run(["wasm-tools", "parse", str(source), "-o", str(output)], check=True)
        output.write_bytes(embed_compiler(output.read_bytes(), binary))
        subprocess.run(["wasm-tools", "validate", str(output)], check=True)
        with a.output.open("xb") as stream:
            stream.write(output.read_bytes())


if __name__ == "__main__":
    main()

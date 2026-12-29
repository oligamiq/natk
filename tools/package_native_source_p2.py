#!/usr/bin/env python3
"""Wrap a trusted native memoryless source-read artifact as a bounded P2 command."""
from __future__ import annotations
import argparse
from pathlib import Path
import re
import subprocess
import tempfile
from package_native_compiler_p2 import bounded, embed_compiler, name, read_leb, sections, CORE_MAGIC

ROOT = Path(__file__).resolve().parents[1]
RUNTIME = ROOT / "runtime/native-source-p2"
STORAGE = ROOT / "runtime/native-compiler-p2/storage.wat"
REQUIRED = {("natk.source.v1", n) for n in ("source_open", "source_read", "source_close")} | {
    ("natk.storage.v1", n) for n in ("provider_open", "block_alloc", "block_len", "block_get", "block_push", "block_set", "block_close", "provider_close")}
OPTIONAL = {("natk.storage.v1", "block_truncate"), ("natk.output.v1", "block_publish")}


def check_core(binary):
    if binary[:8] != CORE_MAGIC:
        raise ValueError("expected Core module")
    imports, exports = [], []
    for tag, _, data in sections(binary):
        if tag not in (1, 2, 3, 7, 10):
            raise ValueError("not a strict memoryless module")
        if tag == 2:
            count, pos = read_leb(data, 0)
            for _ in range(count):
                module, pos = name(data, pos)
                field, pos = name(data, pos)
                if data[pos] != 0:
                    raise ValueError("only function imports allowed")
                _, pos = read_leb(data, pos + 1)
                imports.append((module, field))
            if pos != len(data):
                raise ValueError("trailing imports")
        if tag == 7:
            count, pos = read_leb(data, 0)
            for _ in range(count):
                field, pos = name(data, pos)
                kind = data[pos]
                _, pos = read_leb(data, pos + 1)
                exports.append((field, kind))
            if pos != len(data):
                raise ValueError("trailing exports")
    if not REQUIRED <= set(imports) <= REQUIRED | OPTIONAL or len(imports) != len(set(imports)) or exports != [("_start", 0)]:
        raise ValueError("source backing ABI does not match")
    return ("natk.output.v1", "block_publish") in imports


def alias(s):
    if not re.fullmatch(r"[A-Za-z0-9._-]{1,16}", s) or s in (".", ".."):
        raise argparse.ArgumentTypeError("expected a single safe 1..16 byte alias/basename")
    return s


def mount(s):
    if not re.fullmatch(r"/[A-Za-z0-9_-]{1,63}", s):
        raise argparse.ArgumentTypeError("expected explicit single absolute mount name /NAME")
    return s


def render_wat(a, publication):
    meta = 8192
    arena = meta + a.block_slots * 32
    pages = (arena + a.arena_words * 8 + 65535) // 65536
    storage = STORAGE.read_text()
    # Only retain storage functions and globals, not compiler stdin or diagnostics ABI.
    storage = storage[:storage.index("(func $input_check")] + storage[storage.index('(func (export "provider_open")'):storage.index('(func (export "block_report")')]
    storage = "\n".join(line for line in storage.splitlines()
                         if not line.startswith(("(global $input_", "(global $diagnostics")))
    values = dict(META=meta, ARENA=arena, PAGES=pages, WORDS=a.arena_words,
                  SLOTS=a.block_slots, STORAGE=storage, SOURCE=(RUNTIME/"source.wat").read_text(),
                  TRANSPORT=(RUNTIME/"transport.wat").read_text(), FILESYSTEM=(RUNTIME/"filesystem.wat").read_text(),
                  ALIAS=a.alias, ALIASLEN=len(a.alias), BASENAME=a.basename, BASENAMELEN=len(a.basename),
                  MOUNT=a.mount, MOUNTLEN=len(a.mount), PUBLICATION=int(publication))
    wat = (RUNTIME/"command.wat").read_text()
    while "{{" in wat:
        wat = re.sub(r"\{\{([A-Z]+)\}\}", lambda m: str(values[m[1]]), wat)
    return wat


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("program", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--alias", required=True, type=alias)
    p.add_argument("--basename", required=True, type=alias)
    p.add_argument("--mount", required=True, type=mount)
    p.add_argument("--arena-words", required=True, type=bounded(8 * 1024 * 1024))
    p.add_argument("--block-slots", required=True, type=bounded(65536))
    a = p.parse_args()
    if a.output.exists():
        p.error("output already exists")
    subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value", str(a.program)], check=True)
    binary = a.program.read_bytes()
    try:
        publication = check_core(binary)
    except (ValueError, IndexError) as e:
        p.error(str(e))
    wat = render_wat(a, publication)
    with tempfile.TemporaryDirectory() as d:
        source, output = Path(d)/"command.wat", Path(d)/"command.wasm"
        source.write_text(wat)
        subprocess.run(["wasm-tools", "parse", str(source), "-o", str(output)], check=True)
        output.write_bytes(embed_compiler(output.read_bytes(), binary))
        subprocess.run(["wasm-tools", "validate", str(output)], check=True)
        with a.output.open("xb") as f:
            f.write(output.read_bytes())


if __name__ == "__main__":
    main()

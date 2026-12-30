#!/usr/bin/env python3
"""Create a private benchmark bundle with temporary checked Flavor annotations.

Only the known Input/Block stdlib declarations differ from the stock
bootstrap bundle. No production source file is modified.
"""
import argparse
import hashlib
from pathlib import Path
import sys

sys.dont_write_bytecode = True
from bundle_bootstrap import frame, source_modules


def replace_one(data: bytes, old: bytes, new: bytes) -> bytes:
    if data.count(old) != 1:
        raise ValueError(f"benchmark source declaration changed: {old!r}")
    return data.replace(old, new)


RULES = {
    "std::io::input": [
        (b"#[host(input_len)]", b"#[host(input_len)] #[flavor(stable_read,input,trusted_abi)]"),
        (b"pub fn length(", b"#[flavor(stable_read,input,verified)] #[flavor_cost(core_memoryless,8,1)] pub fn length("),
        (b"#[host(input_byte)]", b"#[host(input_byte)] #[flavor(stable_read_keyed,input,at,trusted_abi)]"),
        (b"pub fn byte(", b"#[flavor(stable_read_keyed,input,at,verified)] #[flavor_cost(core_memoryless,12,1)] pub fn byte("),
    ],
    "alloc::words": [
        (b"#[host(block_len)]", b"#[host(block_len)] #[flavor(stable_read,b,trusted_abi)]"),
        (b"pub fn length(", b"#[flavor(stable_read,b,verified)] #[flavor_cost(core_memoryless,8,1)] pub fn length("),
        (b"#[host(block_get)]", b"#[host(block_get)] #[flavor(stable_read_keyed,b,index,trusted_abi)]"),
        (b"pub fn get(", b"#[flavor(stable_read_keyed,b,index,verified)] #[flavor_cost(core_memoryless,12,1)] pub fn get("),
    ],
}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    frames = []
    applied = set()
    for name, path in source_modules():
        data = path.read_bytes()
        for old, new in RULES.get(name, []):
            data = replace_one(data, old, new)
            applied.add(name)
        frames.append(frame(name, data))
    if applied != set(RULES):
        raise ValueError("missing expected standard modules")
    result = b"".join(frames)
    with args.output.open("xb") as output:
        output.write(result)
    print(f"annotation-only bundle {len(result)}, sha256={hashlib.sha256(result).hexdigest()}")


if __name__ == "__main__":
    main()

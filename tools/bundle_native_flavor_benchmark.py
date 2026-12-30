#!/usr/bin/env python3
"""Create an explicit default or cost-disabled native compiler benchmark.

The production standard library carries its verified Flavor contracts.
The baseline changes only the four supported Core read cost declarations
to zero, so both programs still check identical semantic contracts.
No production source file is modified.
"""
import argparse
import hashlib
from pathlib import Path
import sys

sys.dont_write_bytecode = True
from bundle_bootstrap import frame, source_modules


def disable_cost(data: bytes, cost: int) -> bytes:
    old = f"#[flavor_cost(core_memoryless,{cost},1)]".encode()
    if data.count(old) != 1:
        raise ValueError(f"production read cost declaration changed: {old!r}")
    return data.replace(old, b"#[flavor_cost(core_memoryless,0,1)]")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--cost-disabled", action="store_true",
                        help="retain semantic guarantees, set supported read costs to zero")
    args = parser.parse_args()
    frames = []
    applied = set()
    for name, path in source_modules():
        data = path.read_bytes()
        if name in ("std::io::input", "alloc::words"):
            # Assert expected actual production declarations even when
            # generating the selected (normal default) cost model.
            disabled = disable_cost(disable_cost(data, 8), 12)
            if args.cost_disabled:
                data = disabled
            applied.add(name)
        frames.append(frame(name, data))
    if applied != {"std::io::input", "alloc::words"}:
        raise ValueError("missing expected standard modules")
    result = b"".join(frames)
    with args.output.open("xb") as output:
        output.write(result)
    kind = "cost-disabled baseline" if args.cost_disabled else "production default"
    print(f"{kind} bundle {len(result)}, sha256={hashlib.sha256(result).hexdigest()}")


if __name__ == "__main__":
    main()

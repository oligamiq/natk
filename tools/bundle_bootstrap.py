"""Serialize the actual Natk bootstrap compiler source as a deterministic bundle.

No compilation, dependency fetching, or artifact substitution takes place.
From any cwd:

    python3 tools/bundle_bootstrap.py /tmp/natk-bootstrap.nkb
    python3 tools/bundle_bootstrap.py --decode-status STATUS --bundle /tmp/natk-bootstrap.nkb

The first form writes a *new* file (refuses overwrite) containing a root
executable followed by canonical source module paths in sorted order. All
bootstrap/*.nk and the four explicit backing standard-library modules are
included; no unrelated async stdout/file system modules are included.
The format is path LF decimal byte length LF exact UTF-8 source LF @ LF.
The compiler bootstrap request produced by this tool always has an empty
root path (Core). Native user-program compilation may explicitly choose a
standard output backend via root-only transport path @wasi-p1, @wasi-p2 or
@wasi-p3. This is not Natk source syntax and not an inferred capability.
CRLF/source bytes are preserved, not normalized.

A nonzero compiler status encodes code in low 10 bits, source start in the
next 27 bits, source end in the top 27 bits. Offsets are absolute bundle byte
positions. Codes <100 are not compiler bundle status codes; 100-104 indicate
module/output construction failures, 108 unsupported target request for
this source/profile, 110+n resolver, 130+n layout, 150+n
signature, 200+n body error. Driver allocation/publication errors are
unpacked values >=800. Without a bundle path only raw fields are decoded.
"""
from __future__ import annotations

import argparse
import hashlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def source_modules() -> list[tuple[str, Path]]:
    modules = [(f"bootstrap::{p.stem}", p) for p in (ROOT / "bootstrap").glob("*.nk")]
    modules.extend(
        (name, ROOT / file)
        for name, file in (
            ("alloc::diagnostics", "library/alloc/diagnostics.nk"),
            ("alloc::publish", "library/alloc/publish.nk"),
            ("alloc::words", "library/alloc/words.nk"),
            ("std::io::input", "library/std/io/input.nk"),
        )
    )
    return [("", ROOT / "examples/codes/bootstrap-compile-bundle.nk"), *sorted(modules)]


def frame(path: str, data: bytes) -> bytes:
    data.decode("utf-8", errors="strict")
    return path.encode("utf-8") + b"\n" + str(len(data)).encode("ascii") + b"\n" + data + b"\n@\n"


def write_bundle(output: Path) -> None:
    modules = source_modules()
    data = b"".join(frame(name, path.read_bytes()) for name, path in modules)
    with output.open("xb") as destination:
        destination.write(data)
    print(f"{len(modules)} source units, {len(data)} bytes, sha256={hashlib.sha256(data).hexdigest()}")


def locate(bundle: bytes, offset: int) -> str:
    pos = 0
    while pos < len(bundle):
        header = bundle.index(b"\n", pos)
        length_end = bundle.index(b"\n", header + 1)
        name = bundle[pos:header].decode("utf-8") or "<entry>"
        length = int(bundle[header + 1 : length_end])
        start = length_end + 1
        end = start + length
        if bundle[end : end + 3] != b"\n@\n":
            raise ValueError("invalid bundle source boundary")
        if start <= offset <= end:
            preceding = bundle[start:offset]
            line = preceding.count(b"\n") + 1
            column = len(preceding.rsplit(b"\n", 1)[-1]) + 1
            return f"{name}:{line}:{column} (byte column; source offset {offset-start})"
        if pos <= offset < start:
            return f"{name}:bundle header, offset {offset-pos}"
        pos = end + 3
    return "outside source units"


def decode_status(status: int, bundle: Path | None) -> None:
    if not 0 <= status <= 2**64 - 1:
        raise ValueError("status must be a u64")
    code = status & 1023
    start = (status >> 10) & ((1 << 27) - 1)
    end = status >> 37
    print(f"code={code} start={start} end={end}")
    if bundle is not None and (start != 0 or end != 0):
        data = bundle.read_bytes()
        print(f"start: {locate(data, start)}")
        print(f"end:   {locate(data, end)}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", nargs="?", type=Path)
    parser.add_argument("--decode-status", type=int)
    parser.add_argument("--bundle", type=Path)
    args = parser.parse_args()
    if args.decode_status is not None:
        if args.output:
            parser.error("output and --decode-status are mutually exclusive")
        decode_status(args.decode_status, args.bundle)
    elif args.output is not None and args.bundle is None:
        write_bundle(args.output)
    else:
        parser.error("supply an output path or --decode-status STATUS [--bundle FILE]")


if __name__ == "__main__":
    main()

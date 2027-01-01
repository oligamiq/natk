"""Serialize the actual Natk bootstrap compiler source as a deterministic bundle.

No compilation, dependency fetching, or artifact substitution takes place.
From any cwd:

    python3 tools/bundle_bootstrap.py /tmp/natk-bootstrap.nkb
    python3 tools/bundle_bootstrap.py --decode-status STATUS --bundle /tmp/natk-bootstrap.nkb
    python3 tools/bundle_bootstrap.py /tmp/program.nkb --source main.nk --debug
    python3 tools/bundle_bootstrap.py /tmp/program.nkb --source main.nk --target wasi-p1 --profile release

The first form writes a *new* file (refuses overwrite) containing a root
executable followed by canonical source module paths in sorted order. All
bootstrap/*.nk and the four explicit backing standard-library modules are
included; no unrelated async stdout/file system modules are included.
The format is path LF decimal byte length LF exact UTF-8 source LF @ LF.
The default compiler bootstrap request has the original empty root path
(Core Release). Explicit user-program requests select a target and output
profile through root-only transport metadata: @core-debug, @core-release,
@wasi-p1, @wasi-p2, @wasi-p3 and their -debug variants. Unsupported native
Debug targets are rejected by the compiler (status108), never substituted.
This is not Natk source syntax and is not an inferred capability.
Private admission-test transport --private-typed-test copy|owner|member selects
@typed-copy/@typed-owner/@typed-member (or -dbg). These are requests, never runtime authority;
The private modes support bounded typed-storage phases; owner mode requires
an actual authorized TestOp-bearing layout, member mode a Copy layout and
exact private nonowning identity operations.
CRLF/source bytes are preserved.

A nonzero compiler status encodes code in low 10 bits, source start in the
next 27 bits, source end in the top 27 bits. Offsets are absolute bundle byte
positions. Codes <100 are not compiler bundle status codes; 100-104 indicate
module/output construction failures, 108 unsupported target request for
this source/profile, 110+n resolver, 119-129 bounded public region
signature/source proof (119 valid but representation pending; 122 existential owner witness unproved), 130+n layout,
150+n signature, 200+n body error. Internal status910 with a source span
means static panic lowering is unavailable (no artifact, not source-check
success). The internal exact @panic-check route returns nonzero 911 only for
complete bounded source-only coverage with no Wasm/proof/diagnostic output;
912 means unsupported or incomplete source-only coverage, and 913 means
named Error checking is not implemented. These are not language/host ABI.
Driver allocation/publication errors are otherwise unpacked values >=800. Without a bundle path only raw fields are decoded.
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


def root_marker(target: str, profile: str | None) -> str:
    if target == "core-memoryless":
        if profile is None:
            return ""
        return "@core-" + profile
    return "@" + target + ("-debug" if profile == "debug" else "")


def write_bundle(output: Path, modules: list[tuple[str, Path]] | None = None) -> None:
    if modules is None:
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
    parser.add_argument("--source", type=Path, help="pack an explicit user root source instead of bootstrap compiler sources")
    parser.add_argument("--module", action="append", nargs=2, metavar=("PATH", "FILE"), default=[])
    parser.add_argument("--target", choices=("core-memoryless", "wasi-p1", "wasi-p2", "wasi-p3"), default="core-memoryless")
    parser.add_argument("--private-typed-test", choices=("copy","owner","member"), help="private explicit typed test request (not authority)")
    profile = parser.add_mutually_exclusive_group()
    profile.add_argument("--profile", choices=("release", "debug"))
    profile.add_argument("--debug", dest="profile", action="store_const", const="debug")
    profile.add_argument("--release", "-r", dest="profile", action="store_const", const="release")
    args = parser.parse_args()
    if args.decode_status is not None:
        if args.output or args.source or args.module or args.profile or args.private_typed_test or args.target != "core-memoryless":
            parser.error("bundle creation options and --decode-status are mutually exclusive")
        decode_status(args.decode_status, args.bundle)
    elif args.output is not None and args.bundle is None:
        if args.source is None:
            if args.module or args.profile is not None or args.private_typed_test or args.target != "core-memoryless":
                parser.error("target/profile and modules need --source")
            write_bundle(args.output)
        else:
            modules = [(name, Path(path)) for name, path in args.module]
            names = [name for name, _ in modules]
            if len(set(names)) != len(names) or any(not n or n.startswith("@") or "\n" in n or "\r" in n for n in names):
                parser.error("module paths must be unique canonical source names")
            if args.private_typed_test and args.target!="core-memoryless":
                parser.error("private typed test request cannot be combined with an ordinary target")
            marker=(f"@typed-{args.private_typed_test}"+("-dbg" if args.profile=="debug" else "")) if args.private_typed_test else root_marker(args.target,args.profile)
            write_bundle(args.output, [(marker, args.source), *sorted(modules)])
    else:
        parser.error("supply an output path or --decode-status STATUS [--bundle FILE]")


if __name__ == "__main__":
    main()

"""Actual private Native owner product provenance, never public region output."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path
from test_native_typed_admission import BASE, ROOT, actual, bundle

SOURCE = (ROOT / "natk-core/tests/fixtures/native-member-owner-product.nk").read_text()
MEMBER = ("alloc::typed::test_member", (ROOT / "library/alloc/typed_test_member.nk").read_bytes())

def negatives():
    s = SOURCE
    return [
        ("wrong-origin", s.replace("let(m3,first)=validate_member<Counter>(packed.raw,alias);", "let other=Arena{raw:open(2),marker:8};let(m3,first)=validate_member<Counter>(other.raw,alias);"), 217),
        ("moved-product", s.replace("let alias=id;", "let moved_again=packed;let alias=id;"), 218),
        ("scalar-projection", s.replace("let alias=id;", "let marker=packed.marker;let alias=id;"), 218),
        ("stale", s.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);", "let(m4,again)=validate_member<Counter>(m4,alias);let(empty,p)=take_field<Counter>(residual,.sentinel);"), 218),
        ("unknown-helper", s.replace("fn main()->u64{", "fn pass_arena(a:Arena)->Arena{let closed=finish(a.raw);return Arena{raw:open(2),marker:7};}fn main()->u64{").replace("let m0=moved.raw;", "let recovered=pass_arena(moved);let m0=recovered.raw;"), 217),
    ]

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    for profile, marker in [("release", "@typed-member"), ("debug", "@typed-member-dbg")]:
        for label, src in [("owner-product", SOURCE), ("refusal", SOURCE.replace("open(2)", "open(1)"))]:
            result = actual(args.command, bundle(marker, src.encode(), [BASE, MEMBER]))
            assert result.returncode == 0 and result.stdout, (label, profile, result)
            out = args.output / f"{label}-{profile}.wasm"
            with out.open("xb") as handle:
                handle.write(result.stdout)
            subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value", str(out)], check=True)
            print(f"{label} {profile}: {out.stat().st_size} bytes")
        for label, src, expected in negatives():
            result = actual(args.command, bundle(marker, src.encode(), [BASE, MEMBER]))
            assert result.returncode != 0 and not result.stdout, (label, profile, result)
            status = int(result.stderr.strip()) & 1023
            assert expected == status, (label, profile, status, expected)
            print(f"{label} {profile}: status={status} published=0")
        for marker_bad in ("", "@typed-copy", "@typed-owner", "@core-release", "@wasi-p1"):
            result = actual(args.command, bundle(marker_bad, SOURCE.encode(), [BASE, MEMBER]))
            assert result.returncode != 0 and not result.stdout and int(result.stderr.strip()) & 1023 == 114
    print("NATIVE_MEMBER_OWNER_PRODUCT_GREEN")

if __name__ == "__main__":
    main()

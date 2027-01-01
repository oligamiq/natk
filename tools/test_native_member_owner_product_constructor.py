"""Actual private Native fresh manager constructor; no public region authority."""
from __future__ import annotations
import argparse
import subprocess
from pathlib import Path
from test_native_typed_admission import BASE, ROOT, actual, bundle

SOURCE = (ROOT / "natk-core/tests/fixtures/native-member-owner-product-constructor.nk").read_text()
MEMBER = ("alloc::typed::test_member", (ROOT / "library/alloc/typed_test_member.nk").read_bytes())
DECL = "fn make_arena(budget:u64)->Arena{return Arena{raw:open(budget),marker:7};}"
ARENA = "struct Arena{raw:Memory,marker:u64}"
MODULE = ("model", ("use alloc::typed::Memory;use alloc::typed::open;pub struct Arena{pub raw:Memory,pub marker:u64}pub " + DECL).encode())

def positives():
    return [
        ("constructor", SOURCE, []),
        ("refusal", SOURCE.replace("make_arena(2)", "make_arena(1)"), []),
        ("local", SOURCE.replace(DECL, "fn make_arena(budget:u64)->Arena{let m=open(budget);return Arena{marker:7,raw:m};}"), []),
        ("spacing", SOURCE.replace("open(budget)", "open( budget )"), []),
        ("tail", SOURCE.replace(DECL, "fn make_arena(budget:u64)->Arena{Arena{raw:open(budget),marker:7}}"), []),
        ("imported", SOURCE.replace(ARENA, "use model::Arena;use model::make_arena as create;").replace(DECL, "").replace("make_arena(", "create("), [MODULE]),
    ]

def negatives():
    return [
        ("other-call", SOURCE.replace("validate_member<Counter>(returned.raw,alias)", "validate_member<Counter>(spare.raw,alias)")),
        ("unknown-call", SOURCE.replace("raw:open(budget)", "raw:pass(open(budget))")),
        ("branch", SOURCE.replace(DECL, "fn make_arena(budget:u64)->Arena{if true{return Arena{raw:open(budget),marker:7};}return Arena{raw:open(budget),marker:7};}")),
        ("extra-open", SOURCE.replace(DECL, "fn make_arena(budget:u64)->Arena{let unused=open(1);let closed=finish(unused);return Arena{raw:open(budget),marker:7};}")),
        ("wrong-role", SOURCE.replace(DECL, "fn spoof(budget:u64)->Memory{return open(budget);}fn make_arena(budget:u64)->Arena{return Arena{raw:spoof(budget),marker:7};}")),
    ]

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    for profile, marker in [("release", "@typed-member"), ("debug", "@typed-member-dbg")]:
        for label, src, extra in positives():
            result = actual(args.command, bundle(marker, src.encode(), [BASE, MEMBER, *extra]))
            assert result.returncode == 0 and result.stdout, (label, profile, result)
            out = args.output / f"{label}-{profile}.wasm"
            with out.open("xb") as handle:
                handle.write(result.stdout)
            subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value", str(out)], check=True)
            print(f"{label} {profile}: {out.stat().st_size} bytes")
        for label, src in negatives():
            result = actual(args.command, bundle(marker, src.encode(), [BASE, MEMBER]))
            assert result.returncode != 0 and not result.stdout, (label, profile, result)
            assert int(result.stderr.strip()) & 1023 == 217, (label, profile, result.stderr)
            print(f"{label} {profile}: status=217 published=0")
        for mode in ("", "@typed-copy", "@typed-owner", "@core-release", "@wasi-p1"):
            result = actual(args.command, bundle(mode, SOURCE.encode(), [BASE, MEMBER]))
            assert result.returncode != 0 and not result.stdout and int(result.stderr.strip()) & 1023 == 114
    print("NATIVE_MEMBER_OWNER_PRODUCT_CONSTRUCTOR_GREEN")

if __name__ == "__main__":
    main()

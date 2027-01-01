"""Actual E4d private manager product proof with exact nominal instantiation.

Run against the verified Native compiler command. Public modes still deny
the private member authority; this gate introduces no public ABI.
"""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path
from test_native_typed_admission import BASE, ROOT, actual, bundle

SOURCE = (ROOT / "natk-core/tests/fixtures/native-member-generic-owner-product.nk").read_text()
PHANTOM = SOURCE.replace("Arena<M>", "Arena<M,B>").replace("Arena<Memory>", "Arena<Memory,u64>")
MEMBER = ("alloc::typed::test_member", (ROOT / "library/alloc/typed_test_member.nk").read_bytes())
ARENA = "#[noncopy] struct Arena<M>{raw:M,marker:u64}"
DECL = "fn make_arena(budget:u64)->Arena<Memory>{return Arena{raw:open(budget),marker:7};}"
TRANSFER = "fn pass_arena(a:Arena<Memory>)->Arena<Memory>{let b=a;return b;}"
PACK = "let packed:Arena<Memory> = Arena{raw:m2,marker:9};"
MODEL = (
    "model",
    ("use alloc::typed::Memory;use alloc::typed::open;"
     "#[noncopy] pub struct Arena<M>{pub raw:M,pub marker:u64}pub " + DECL).encode(),
)


def positives():
    imported = SOURCE.replace(ARENA, "use model::Arena;use model::make_arena as create;").replace(DECL, "").replace("make_arena(", "create(")
    return [
        ("generic-owner-product", SOURCE, []),
        ("phantom", PHANTOM, []),
        ("refusal", SOURCE.replace("make_arena(2)", "make_arena(1)"), []),
        ("local", SOURCE.replace(DECL, "fn make_arena(budget:u64)->Arena<Memory>{let m=open(budget);return Arena{marker:7,raw:m};}"), []),
        ("tail", SOURCE.replace(DECL, "fn make_arena(budget:u64)->Arena<Memory>{Arena{raw:open(budget),marker:7}}"), []),
        ("spacing", SOURCE.replace("open(budget)", "open( budget )"), []),
        ("imported", imported, [MODEL]),
        ("reordered", SOURCE.replace(PACK, "let packed:Arena<Memory> = Arena{marker:9,raw:m2};"), []),
    ]


def negatives():
    # Exact observed Stage0 status in both profiles. Keep the distinction
    # between ordinary layout/type rejection and private provenance denial.
    return [
        ("different-generic-argument", PHANTOM.replace("a:Arena<Memory,u64>", "a:Arena<Memory,bool>").replace("->Arena<Memory,u64>{let b=a;return b;}", "->Arena<Memory,bool>{let b=a;return b;}"), 217),
        ("wrong-nominal", SOURCE.replace(TRANSFER, "#[noncopy] struct Other<M>{raw:M,marker:u64}fn pass_arena(a:Other<Memory>)->Other<Memory>{let b=a;return b;}"), 217),
        ("wrong-repack-context", SOURCE.replace(PACK, "let packed:Arena<u64> = Arena{raw:m2,marker:9};"), 137),
        ("missing-context", SOURCE.replace(PACK, "let packed=Arena{raw:m2,marker:9};"), 218),
        ("missing-field", SOURCE.replace("Arena{raw:open(budget),marker:7}", "Arena{raw:open(budget)}"), 218),
        ("duplicate-owner", SOURCE.replace("Arena{raw:open(budget),marker:7}", "Arena{raw:open(budget),raw:open(1),marker:7}"), 218),
        ("other-call", SOURCE.replace("validate_member<Counter>(returned.raw,alias)", "validate_member<Counter>(spare.raw,alias)"), 217),
        ("unknown-call", SOURCE.replace("raw:open(budget)", "raw:pass(open(budget))"), 217),
        ("branch", SOURCE.replace(DECL, "fn make_arena(budget:u64)->Arena<Memory>{if true{return Arena{raw:open(budget),marker:7};}return Arena{raw:open(budget),marker:7};}"), 217),
        ("moved", SOURCE.replace("let moved=pass_arena(arena);", "let moved=pass_arena(arena);let duplicate=pass_arena(arena);"), 218),
        ("stale", SOURCE.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);", "let(m4,again)=validate_member<Counter>(m4,alias);let(empty,p)=take_field<Counter>(residual,.sentinel);"), 218),
    ]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    for profile, marker in [("release", "@typed-member"), ("debug", "@typed-member-dbg")]:
        for label, source, extra in positives():
            result = actual(args.command, bundle(marker, source.encode(), [BASE, MEMBER, *extra]))
            assert result.returncode == 0 and result.stdout, (label, profile, result)
            out = args.output / f"{label}-{profile}.wasm"
            with out.open("xb") as handle:
                handle.write(result.stdout)
            subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value", str(out)], check=True)
            print(f"{label} {profile}: {out.stat().st_size} bytes")
        for label, source, expected in negatives():
            result = actual(args.command, bundle(marker, source.encode(), [BASE, MEMBER]))
            assert result.returncode != 0 and not result.stdout, (label, profile, result)
            status=int(result.stderr.strip()) & 1023
            assert status == expected, (label, profile, status, expected)
            print(f"{label} {profile}: status={status} published=0")
        for mode in ("", "@typed-copy", "@typed-owner", "@core-release", "@wasi-p1"):
            result = actual(args.command, bundle(mode, SOURCE.encode(), [BASE, MEMBER]))
            assert result.returncode != 0 and not result.stdout and int(result.stderr.strip()) & 1023 == 114
    print("NATIVE_MEMBER_GENERIC_OWNER_PRODUCT_GREEN")


if __name__ == "__main__":
    main()

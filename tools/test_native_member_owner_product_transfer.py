"""Actual private Native manager product transfer; no public region authority."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path
from test_native_typed_admission import BASE, ROOT, actual, bundle

SOURCE = (ROOT / "natk-core/tests/fixtures/native-member-owner-product-transfer.nk").read_text()
MEMBER = ("alloc::typed::test_member", (ROOT / "library/alloc/typed_test_member.nk").read_bytes())
DECL = "fn pass_arena(a:Arena)->Arena{let b=a;return b;}"
ARENA = "struct Arena{raw:Memory,marker:u64}"
MODULE = ("model", ("use alloc::typed::Memory;pub struct Arena{pub raw:Memory,pub marker:u64}pub " + DECL).encode())

def imported():
    return SOURCE.replace(ARENA, "use model::Arena;use model::pass_arena as move_manager;").replace(DECL, "").replace("pass_arena(", "move_manager(")

def negatives():
    s = SOURCE
    return [
        ("effectful", s.replace(DECL, "fn pass_arena(a:Arena)->Arena{let closed=finish(a.raw);return Arena{raw:open(2),marker:7};}"), 217),
        ("branch", s.replace(DECL, "fn pass_arena(a:Arena)->Arena{if true{return a;}return a;}"), 217),
        ("moved", s.replace("let moved=pass_arena(arena);", "let moved=pass_arena(arena);let duplicate=pass_arena(arena);"), 218),
        ("wrong-nominal", s.replace(DECL, "struct OtherArena{raw:Memory,marker:u64}fn pass_arena(a:OtherArena)->OtherArena{let b=a;return b;}"), 217),
        ("generic", s.replace(DECL, "fn pass_arena<T>(a:T)->T{let mut b=a;return b;}").replace("pass_arena(arena)","pass_arena<Arena>(arena)").replace("pass_arena(packed)","pass_arena<Arena>(packed)"), 217),
        ("extra-input", s.replace(DECL, "fn pass_arena(a:Arena,ignored:u64)->Arena{let b=a;return b;}").replace("pass_arena(arena)","pass_arena(arena,1)").replace("pass_arena(packed)","pass_arena(packed,1)"), 217),
        ("stale", s.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);", "let(m4,again)=validate_member<Counter>(m4,alias);let(empty,p)=take_field<Counter>(residual,.sentinel);"), 218),
    ]

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    for profile, marker in [("release", "@typed-member"), ("debug", "@typed-member-dbg")]:
        for label, src, extra in [
            ("owner-transfer", SOURCE, []),
            ("refusal", SOURCE.replace("open(2)", "open(1)"), []),
            ("tail", SOURCE.replace(DECL, "fn pass_arena(a:Arena)->Arena{let b=a;b}"), []),
            ("direct", SOURCE.replace(DECL, "fn pass_arena(a:Arena)->Arena{return a;}"), []),
            ("imported", imported(), [MODULE]),
        ]:
            result=actual(args.command,bundle(marker,src.encode(),[BASE,MEMBER,*extra]))
            assert result.returncode==0 and result.stdout,(label,profile,result)
            out=args.output/f"{label}-{profile}.wasm"
            with out.open("xb") as handle:
                handle.write(result.stdout)
            subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(out)],check=True)
            print(f"{label} {profile}: {out.stat().st_size} bytes")
        for label,src,expected in negatives():
            result=actual(args.command,bundle(marker,src.encode(),[BASE,MEMBER]))
            assert result.returncode!=0 and not result.stdout,(label,profile,result)
            status=int(result.stderr.strip())&1023
            assert expected==status,(label,profile,status,expected)
            print(f"{label} {profile}: status={status} published=0")
        for mode in ("","@typed-copy","@typed-owner","@core-release","@wasi-p1"):
            result=actual(args.command,bundle(mode,SOURCE.encode(),[BASE,MEMBER]))
            assert result.returncode!=0 and not result.stdout and int(result.stderr.strip())&1023==114
    print("NATIVE_MEMBER_OWNER_PRODUCT_TRANSFER_GREEN")

if __name__ == "__main__":
    main()

"""Actual private E4e ordinary generic owner transfer; no public authority."""
from __future__ import annotations
import argparse
import subprocess
from pathlib import Path
from test_native_typed_admission import BASE, ROOT, actual, bundle

SOURCE=(ROOT/"natk-core/tests/fixtures/native-member-generic-owner-transfer.nk").read_text()
NONGENERIC=(ROOT/"natk-core/tests/fixtures/native-member-owner-product-transfer.nk").read_text()
MEMBER=("alloc::typed::test_member",(ROOT/"library/alloc/typed_test_member.nk").read_bytes())
DECL="fn pass_arena<M>(a:Arena<M>)->Arena<M>{let b=a;return b;}"
ARENA="#[noncopy] struct Arena<M>{raw:M,marker:u64}"
MODEL=("model",("#[noncopy] pub struct Arena<M>{pub raw:M,pub marker:u64}pub "+DECL).encode())
PHANTOM=SOURCE.replace("Arena<M>","Arena<M,B>").replace("Arena<Memory>","Arena<Memory,u64>").replace("pass_arena<M>","pass_arena<M,B>").replace("pass_arena<Memory>","pass_arena<Memory,u64>")
KEYS=SOURCE.replace("pass_arena<M>","pass_arena<M,B>").replace("pass_arena<Memory>(arena)","pass_arena<Memory,u64>(arena)").replace("pass_arena<Memory>(packed)","pass_arena<Memory,bool>(packed)")
MARKER="trait Flag{}#[copy]struct Marker{v:u64}impl Flag for Marker{}"
INLINE=SOURCE.replace(DECL,MARKER+"fn pass_arena<M,B:Flag>(a:Arena<M>)->Arena<M>{let b=a;return b;}").replace("pass_arena<Memory>","pass_arena<Memory,Marker>")
WHERE=SOURCE.replace(DECL,MARKER+"fn pass_arena<M,B>(a:Arena<M>)->Arena<M> where B:Flag{let b=a;return b;}").replace("pass_arena<Memory>","pass_arena<Memory,Marker>")

def positives():
    imported=SOURCE.replace(ARENA,"use model::Arena;use model::pass_arena as move_manager;").replace(DECL,"").replace("pass_arena<Memory>","move_manager<Memory>")
    identity=SOURCE.replace(DECL,"fn pass_arena<T>(a:T)->T{let b=a;return b;}").replace("pass_arena<Memory>","pass_arena<Arena<Memory>>")
    old_identity=NONGENERIC.replace("fn pass_arena(a:Arena)->Arena{let b=a;return b;}","fn pass_arena<T>(a:T)->T{return a;}").replace("pass_arena(arena)","pass_arena<Arena>(arena)").replace("pass_arena(packed)","pass_arena<Arena>(packed)")
    return [
        ("generic-transfer",SOURCE,[]),("refusal",SOURCE.replace("make_arena(2)","make_arena(1)"),[]),
        ("tail",SOURCE.replace(DECL,"fn pass_arena<M>(a:Arena<M>)->Arena<M>{a}"),[]),
        ("direct",SOURCE.replace(DECL,"fn pass_arena<M>(a:Arena<M>)->Arena<M>{return a;}"),[]),
        ("phantom",PHANTOM,[]),("same-signature-distinct-keys",KEYS,[]),
        ("identity",identity,[]),("nongeneric-owner-identity",old_identity,[]),
        ("imported",imported,[MODEL]),
    ]

def negatives():
    return [
        ("effectful-recreate",SOURCE.replace(DECL,"fn pass_arena<M>(a:Arena<M>)->Arena<M>{let closed=finish(a.raw);return Arena{raw:open(2),marker:7};}")),
        ("duplicate-body",SOURCE.replace(DECL,"fn pass_arena<M>(a:Arena<M>)->Arena<M>{let b=a;let c=a;return c;}")),
        ("wrong-nominal",SOURCE.replace(DECL,"#[noncopy] struct Other<M>{raw:M,marker:u64}fn pass_arena<M>(a:Other<M>)->Other<M>{let b=a;return b;}")),
        ("wrong-argument",PHANTOM.replace("pass_arena<Memory,u64>(arena)","pass_arena<Memory,bool>(arena)")),
        ("missing-argument",SOURCE.replace("pass_arena<Memory>(arena)","pass_arena(arena)")),
        ("branch",SOURCE.replace(DECL,"fn pass_arena<M>(a:Arena<M>)->Arena<M>{if true{return a;}return a;}")),
        ("nested",SOURCE.replace(DECL,"fn inner<T>(a:T)->T{return a;}fn pass_arena<M>(a:Arena<M>)->Arena<M>{return inner<Arena<M>>(a);}")),
        ("typed-local",SOURCE.replace("let b=a;return b;","let b:Arena<M> = a;return b;")),
        ("mutable-local",SOURCE.replace("let b=a;return b;","let mut b=a;return b;")),
        ("shadow",SOURCE.replace("let b=a;return b;","let a=a;return a;")),
        ("extra-parameter",SOURCE.replace(DECL,"fn pass_arena<M>(a:Arena<M>,n:u64)->Arena<M>{return a;}").replace("pass_arena<Memory>(arena)","pass_arena<Memory>(arena,1)").replace("pass_arena<Memory>(packed)","pass_arena<Memory>(packed,1)")),
        ("inline-bound",INLINE),("where-bound",WHERE),
        ("fresh-generic",SOURCE.replace("fn make_arena(budget:u64)","fn make_arena<T>(budget:u64)").replace("make_arena(2)","make_arena<u64>(2)").replace("make_arena(1)","make_arena<u64>(1)")),
        ("other-call",SOURCE.replace("validate_member<Counter>(returned.raw,alias)","validate_member<Counter>(spare.raw,alias)")),
        ("moved",SOURCE.replace("let moved=pass_arena<Memory>(arena);","let moved=pass_arena<Memory>(arena);let duplicate=pass_arena<Memory>(arena);")),
        ("stale",SOURCE.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);","let(m4,again)=validate_member<Counter>(m4,alias);let(empty,p)=take_field<Counter>(residual,.sentinel);")),
    ]

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("command",type=Path);p.add_argument("output",type=Path)
    args=p.parse_args()
    for profile,marker in [("release","@typed-member"),("debug","@typed-member-dbg")]:
        for label,src,extra in positives():
            r=actual(args.command,bundle(marker,src.encode(),[BASE,MEMBER,*extra]))
            assert r.returncode==0 and r.stdout,(label,profile,r)
            out=args.output/f"{label}-{profile}.wasm"
            with out.open("xb") as f:f.write(r.stdout)
            subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(out)],check=True)
            print(f"{label} {profile}: {out.stat().st_size} bytes")
        for label,src in negatives():
            r=actual(args.command,bundle(marker,src.encode(),[BASE,MEMBER]))
            assert r.returncode!=0 and not r.stdout,(label,profile,r)
            status=int(r.stderr.strip())&1023
            expected=218 if label in ("moved","stale") else 217
            assert status==expected,(label,profile,status,expected)
            print(f"{label} {profile}: status={status} published=0")
        for mode in ("","@typed-copy","@typed-owner","@core-release","@wasi-p1"):
            r=actual(args.command,bundle(mode,SOURCE.encode(),[BASE,MEMBER]))
            assert r.returncode!=0 and not r.stdout and int(r.stderr.strip())&1023==114
    print("NATIVE_MEMBER_GENERIC_OWNER_TRANSFER_GREEN")
if __name__=="__main__":main()

"""Exercise actual private Native local Copy product/tuple identity proof."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path
from test_native_typed_admission import BASE, ROOT, actual, bundle
from test_native_member_identity import MEMBER

SOURCE = (ROOT / "natk-core/tests/fixtures/native-member-copy-aggregate.nk").read_text()


def negatives():
    s = SOURCE
    return [
        ("stale-product", s.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);", "let(m4,late)=validate_member<Counter>(m4,again.inner.member);let(empty,p)=take_field<Counter>(residual,.sentinel);"), 218),
        ("stale-tuple", s.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);", "let(late,tag)=tuple;let(empty,p)=take_field<Counter>(residual,.sentinel);"), 218),
        ("stale-scalar-projection", s.replace("+local_stamp;", "+unpacked.stamp;"), 218),
        ("cross-domain", s.replace("validate_member<Counter>(m3,again.inner.member)", "validate_member<Counter>(open(2),again.inner.member)"), 217),
        ("ordinary-product", s.replace("fn main()->u64{", "fn leak(v:Envelope)->u64{return 0;}fn main()->u64{").replace("let twin=wrapped;", "let twin=wrapped;let escaped=leak(twin);"), 218),
        ("ordinary-tuple", s.replace("fn main()->u64{", "fn leak(v:(Envelope,u64))->u64{return 0;}fn main()->u64{").replace("let (unpacked,stamp)=tuple;", "let escaped=leak(tuple);let (unpacked,stamp)=tuple;"), 218),
        ("mutable-carrier", s.replace("let wrapped=Envelope", "let mut wrapped=Envelope").replace("let twin=wrapped;", "wrapped.stamp=9;let twin=wrapped;"), 218),
        ("owner-carrier", s.replace("struct Envelope{stamp:u64,inner:Inner}", "struct Envelope{stamp:u64,inner:Inner,owner:Memory}").replace("Inner{member:id},stamp:7}", "Inner{member:id},stamp:7,owner:m2}"), 218),
        ("wrong-nominal", s.replace("struct Inner{member:MemberId<Counter>}", "struct Other{value:u64,sentinel:u64}struct Inner{member:MemberId<Other>}"), 218),
        ("untyped-tuple", s.replace("let tuple:(Envelope,u64)=(wrapped,n);", "let tuple=(wrapped,n);"), 218),
        ("owner-tuple", s.replace("let tuple:(Envelope,u64)=(wrapped,n);", "let illegal:(Envelope,Memory)=(wrapped,m2);let tuple:(Envelope,u64)=(wrapped,n);"), 218),
        ("opaque-owner-tuple", s.replace("let tuple:(Envelope,u64)=(wrapped,n);", "let illegal:(Envelope,Memory)=(wrapped,pass(m2));let tuple:(Envelope,u64)=(wrapped,n);"), 218),
        ("deep-opaque-owner-tuple", s.replace("let tuple:(Envelope,u64)=(wrapped,n);", "let stranger=open(1);let opaque=pass(stranger);let illegal:(Envelope,Memory)=" + "(" * 36 + "(wrapped,opaque)" + ")" * 36 + ";let (carrier,returned)=illegal;let closed=finish(returned);let tuple:(Envelope,u64)=(wrapped,n);"), 218),
    ]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("command", type=Path)
    p.add_argument("output", type=Path)
    args = p.parse_args()
    for profile, marker in [("release", "@typed-member"), ("debug", "@typed-member-dbg")]:
        r = actual(args.command, bundle(marker, SOURCE.encode(), [BASE, MEMBER]))
        assert r.returncode == 0 and r.stdout, (profile, r)
        out = args.output / f"aggregate-{profile}.wasm"
        with out.open("xb") as f:
            f.write(r.stdout)
        subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value", str(out)], check=True)
        print(f"aggregate {profile}: {out.stat().st_size} B")
        for name, src, expected in negatives():
            payload = bundle(marker, src.encode(), [BASE, MEMBER])
            r = actual(args.command, payload)
            packed = int(r.stderr.strip())
            status = packed & 1023
            assert r.returncode != 0 and not r.stdout and status == expected, (name, profile, r)
            start, end = (packed >> 10) & 134217727, (packed >> 37) & 134217727
            print(f"{name} {profile}: status={status} span={payload[start:end]!r} published=0")
    print("NATIVE_MEMBER_COPY_AGGREGATE_GREEN")


if __name__ == "__main__":
    main()

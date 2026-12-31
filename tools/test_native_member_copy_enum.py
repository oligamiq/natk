"""Actual private Native known Copy enum variant, payload and match proof."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path
from test_native_typed_admission import BASE, ROOT, actual, bundle
from test_native_member_identity import MEMBER

SOURCE = (ROOT / "natk-core/tests/fixtures/native-member-copy-enum.nk").read_text()


def programs():
    s = SOURCE
    return [
        ("direct", s),
        ("bare-context", s.replace("Maybe::None", "None").replace("Maybe::Some", "Some").replace("let alias=present;", "let alias:Maybe<MemberId<Counter>> = present;")),
        ("concrete", s.replace("enum Maybe<T>{None,Some(T)}", "enum Maybe{None,Some(MemberId<Counter>)}").replace("Maybe<MemberId<Counter>>", "Maybe")),
        ("nested-product", s.replace("enum Maybe<T>{None,Some(T)}", "struct Envelope{member:MemberId<Counter>}enum Maybe<T>{None,Some(T)}")
         .replace("let present:Maybe<MemberId<Counter>> = Maybe::Some(id);", "let wrapped=Envelope{member:id};let present:Maybe<Envelope> = Maybe::Some(wrapped);")
         .replace("validate_member<Counter>(m2,member_alias)", "validate_member<Counter>(m2,member_alias.member)")),
    ]


def negatives():
    s = SOURCE
    return [
        ("absent-no-payload", s.replace("Maybe::Some(no_id)=>{", "Maybe::Some(no_id)=>{let(m2,tag)=validate_member<Counter>(m2,no_id);"), 217),
        ("stale-enum", s.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);", "let late=alias;let(empty,p)=take_field<Counter>(residual,.sentinel);"), 218),
        ("cross-domain", s.replace("validate_member<Counter>(m2,member_alias)", "validate_member<Counter>(open(2),member_alias)"), 217),
        ("ordinary-escape", s.replace("fn main()->u64{", "fn leak(v:Maybe<MemberId<Counter>>)->u64{return 0;}fn main()->u64{").replace("let alias=present;", "let alias=present;let escaped=leak(alias);"), 218),
        ("wrong-nominal", s.replace("struct Counter{value:u64,sentinel:u64}", "struct Counter{value:u64,sentinel:u64}struct Other{value:u64,sentinel:u64}").replace("let present:Maybe<MemberId<Counter>>", "let present:Maybe<MemberId<Other>>"), 218),
        ("mutable-enum", s.replace("let present:Maybe", "let mut present:Maybe").replace("let alias=present;", "present=Maybe::None;let alias=present;"), 218),
        ("wrong-variant", s.replace("enum Maybe<T>{None,Some(T)}", "enum Maybe<T>{None,Some(T)}enum Foreign<T>{None,Some(T)}").replace("let alias=present;", "let foreign:Foreign<MemberId<Counter>> = Foreign::None;let alias=present;").replace("Maybe::Some(member_alias)", "Foreign::Some(member_alias)"), 218),
        ("owner-enum", s.replace("enum Maybe<T>{None,Some(T)}", "enum Maybe<T>{None,Some(T),Owner(Memory)}"), 218),
        ("untyped-variant", s.replace("let present:Maybe<MemberId<Counter>> = Maybe::Some(id);", "let present=Maybe::Some(id);"), 218),
        ("unselected-real-owner", s.replace("let wrong=release_outstate<Counter>(m2,empty);", "let wrong=release_outstate<Counter>(open(2),empty);"), 217),
    ]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("command", type=Path)
    p.add_argument("output", type=Path)
    args = p.parse_args()
    for profile, marker in [("release", "@typed-member"), ("debug", "@typed-member-dbg")]:
        for family, src in programs():
            r = actual(args.command, bundle(marker, src.encode(), [BASE, MEMBER]))
            assert r.returncode == 0 and r.stdout, (family, profile, r)
            out = args.output / f"{family}-{profile}.wasm"
            with out.open("xb") as f:
                f.write(r.stdout)
            subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value", str(out)], check=True)
            print(f"{family} {profile}: {out.stat().st_size} B")
        for name, src, expected in negatives():
            assert src != SOURCE, (name, "negative mutation absent")
            payload = bundle(marker, src.encode(), [BASE, MEMBER])
            r = actual(args.command, payload)
            packed = int(r.stderr.strip())
            status = packed & 1023
            assert r.returncode != 0 and not r.stdout and status == expected, (name, profile, r)
            a, z = (packed >> 10) & 134217727, (packed >> 37) & 134217727
            print(f"{name} {profile}: status={status} span={payload[a:z]!r} published=0")
    print("NATIVE_MEMBER_COPY_ENUM_GREEN")


if __name__ == "__main__":
    main()

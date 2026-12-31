"""Actual private Copy match-expression consensus of nonowning identity."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path
from test_native_typed_admission import BASE, ROOT, actual, bundle
from test_native_member_identity import MEMBER

SOURCE = (ROOT / "natk-core/tests/fixtures/native-member-copy-join.nk").read_text()
DISTINCT = (ROOT / "natk-core/tests/fixtures/native-member-copy-join-distinct.nk").read_text()
PREFIX = "let present:Maybe<MemberId<Counter>> = match g{"


def cross_control():
    return (DISTINCT.replace("open(4)","open(2)")
            .replace("reserve<Counter>(m2)", "reserve<Counter>(open(2))")
            .replace("release_outstate<Counter>(m3,e0)", "release_outstate<Counter>(m2,e0)")
            .replace("return finish(m4)+2000+e;", "return finish(m4)+finish(m3)+2000+e;")
            .replace("let m2=release_outstate<Counter>(m3,other_empty);", "let second_done=release_outstate<Counter>(m3,other_empty);let c=finish(second_done);"))

def nested_control():
    return (SOURCE.replace("enum Maybe<T>","struct Envelope{member:MemberId<Counter>,stamp:u64}enum Maybe<T>")
            .replace("let present:Maybe<MemberId<Counter>>","let present:Maybe<Envelope>")
            .replace("Gate::Left=>Maybe::Some(id)","Gate::Left=>Maybe::Some(Envelope{member:id,stamp:0})")
            .replace("Gate::Right=>Maybe::Some(id)","Gate::Right=>Maybe::Some(Envelope{member:id,stamp:1})")
            .replace("validate_member<Counter>(m2,member_alias)","validate_member<Counter>(m2,member_alias.member)"))

def programs():
    s = SOURCE
    return [
        ("left", s),
        ("right", s.replace("s,.value,41", "s,.value,43")),
        ("direct", s.replace(PREFIX, "let merged:MemberId<Counter> = match g{")
         .replace("Gate::Left=>Maybe::Some(id)", "Gate::Left=>id")
         .replace("Gate::Right=>Maybe::Some(id)", "Gate::Right=>id")
         .replace("let alias=present;", "let present:Maybe<MemberId<Counter>> = Maybe::Some(merged);let alias=present;")),
        ("known-payload", s.replace(PREFIX, "let known:Maybe<MemberId<Counter>> = Maybe::Some(id);let present:Maybe<MemberId<Counter>> = match known{")
         .replace("Gate::Left=>Maybe::Some(id)", "Maybe::Some(bound)=>Maybe::Some(bound)")
         .replace("Gate::Right=>Maybe::Some(id)", "Maybe::None=>Maybe::Some(id)")),
        ("distinct-control", DISTINCT),
        ("cross-control",cross_control()),
        ("nested-control",nested_control()),
    ]


def negatives():
    s=SOURCE
    return [
        ("changed-owner",nested_control().replace("stamp:0","stamp:finish(m2)"),219),
        ("different-tag", s.replace("Gate::Right=>Maybe::Some(id)", "Gate::Right=>Maybe::None"), 219),
        ("different-member", DISTINCT.replace("Gate::Right=>Maybe::Some(id)", "Gate::Right=>Maybe::Some(other_id)"), 219),
        ("different-domain",cross_control().replace("Gate::Right=>Maybe::Some(id)","Gate::Right=>Maybe::Some(other_id)"),219),
        ("unselected-payload", programs()[3][1].replace("let known:Maybe<MemberId<Counter>> = Maybe::Some(id)", "let known:Maybe<MemberId<Counter>> = Maybe::None"), 218),
        ("plain-shadow",s.replace("enum Gate{Left,Right}", "enum Gate{Left(u64),Right}").replace("return Gate::Left;", "return Gate::Left(41);").replace("Gate::Left=>Maybe::Some(id)", "Gate::Left(id)=>Maybe::Some(id)"),218),
        ("untyped", s.replace(PREFIX, "let present=match g{"), 220),
        ("terminal-arm", s.replace("Gate::Right=>Maybe::Some(id)", "Gate::Right=>return 0"), 218),
        ("ordinary-escape", s.replace("fn main()->u64{", "fn leak(v:Maybe<MemberId<Counter>>)->u64{return 0;}fn main()->u64{").replace("let alias=present;", "let alias=present;let escaped=leak(alias);"),218),
        ("return-escape",s.replace("let alias=present;", "let alias=present;return alias;"),218),
        ("stale-join",s.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);", "let late=alias;let(empty,p)=take_field<Counter>(residual,.sentinel);"),218),
    ]


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("command",type=Path)
    p.add_argument("output",type=Path)
    args=p.parse_args()
    for profile,marker in [("release","@typed-member"),("debug","@typed-member-dbg")]:
        for family,src in programs():
            payload=bundle(marker,src.encode(),[BASE,MEMBER])
            r=actual(args.command,payload)
            if r.returncode:
                packed=int(r.stderr.strip())
                a,z=(packed>>10)&134217727,(packed>>37)&134217727
                print(f"{family} {profile}: status={packed&1023} span={payload[a:z]!r}",flush=True)
            assert r.returncode==0 and r.stdout,(family,profile,r)
            out=args.output / f"{family}-{profile}.wasm"
            with out.open("xb") as f:
                f.write(r.stdout)
            subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(out)],check=True)
            print(f"{family} {profile}: {out.stat().st_size} B",flush=True)
        for name,src,expected in negatives():
            assert src not in [SOURCE,DISTINCT],(name,"negative mutation absent")
            payload=bundle(marker,src.encode(),[BASE,MEMBER])
            r=actual(args.command,payload)
            packed=int(r.stderr.strip())
            status=packed&1023
            a,z=(packed>>10)&134217727,(packed>>37)&134217727
            print(f"{name} {profile}: status={status} span={payload[a:z]!r} published={len(r.stdout)}",flush=True)
            assert r.returncode!=0 and not r.stdout and status==expected,(name,profile,r)
    print("NATIVE_MEMBER_COPY_JOIN_GREEN")


if __name__=="__main__":
    main()

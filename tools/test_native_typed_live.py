"""Require actual Native Copy commit/read/take/residual release."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path

from test_native_typed_admission import BASE, OWNER, ROOT, actual, bundle

FIXTURES = ROOT / "natk-core/tests/fixtures"


def fixture(name: str) -> str:
    return (FIXTURES / name).read_text()


def positive_cases() -> dict[str, str]:
    simple = fixture("native-typed-commit.nk")
    mixed = fixture("native-typed-commit-mixed.nk")
    distinct = fixture("native-typed-commit-distinct.nk")
    order = fixture("native-typed-commit-release-order.nk")
    return {
        "one": simple,
        "nested-read": fixture("native-typed-commit-nested-read.nk"),
        "tuple-move": fixture("native-typed-commit-tuple-move.nk"),
        "take-only": fixture("native-typed-commit-take-only.nk"),
        "read-both": fixture("native-typed-commit-read-both.nk"),
        "initial-refusal": simple.replace("open(2)", "open(1)"),
        "mixed-success": mixed,
        "mixed-retry": mixed.replace("open(4)", "open(2)"),
        "distinct-success": distinct,
        "distinct-refusal": distinct.replace("open(4)", "open(2)"),
        "outstate-first": order,
        "outstate-first-refusal": order.replace("open(4)", "open(2)"),
    }


def negative_cases() -> list[tuple[str, str, int]]:
    s = fixture("native-typed-commit.nk")
    d = fixture("native-typed-commit-distinct.nk")
    residual = s.replace("let (out1,v)=read_field<Cell>(out,.left);",
                         "let (out1,x)=take_field<Cell>(out,.left);").replace(
                         "let (out2,x)=take_field<Cell>(out1,.left);",
                         "let (out2,v)=read_field<Cell>(out1,.right);")
    return [
        ("partial-commit", s.replace("let s2=init_field<Cell>(s1,.right,25);","let s2=s1;"),217),
        ("double-take", s.replace("take_field<Cell>(out2,.right)","take_field<Cell>(out2,.left)"),217),
        ("moved-before-take", s.replace("take_field<Cell>(out1,.left)","take_field<Cell>(out,.left)"),218),
        ("release-residual-nonempty", s.replace("let (out3,y)=take_field<Cell>(out2,.right);","let out3=out2;let y:u64=0;"),217),
        ("read-before-commit", s.replace("let out=commit<Cell>(s2);","let out=s2;"),217),
        ("commit-twice", s.replace("let (out1,v)=read_field<Cell>(out,.left);","let again=commit<Cell>(out);let (out1,v)=read_field<Cell>(again,.left);"),217),
        ("raw-field-index", s.replace("read_field<Cell>(out,.left)","read_field<Cell>(out,0)"),205),
        ("rollback-live", s.replace("let (out2,x)=take_field<Cell>(out1,.left);","let (out2,x)=rollback_field<Cell>(out1,.left);").replace("use alloc::typed::commit;","use alloc::typed::commit;use alloc::typed::rollback_field;"),217),
        ("ordinary-outstate-escape", s.replace("let (out3,y)=take_field<Cell>(out2,.right);","let escaped=hide(out2);let (out3,y)=take_field<Cell>(escaped,.right);").replace("fn main()","use alloc::typed::Outstate;fn hide(s:Outstate<Cell>)->Outstate<Cell>{return s;}fn main()"),218),
        ("read-residual-remaining", residual,217),
        ("read-residual-taken", residual.replace("read_field<Cell>(out1,.right)","read_field<Cell>(out1,.left)"),217),
        ("read-drained", s.replace("let m2=release_outstate<Cell>(m1,out3);","let (again,z)=read_field<Cell>(out3,.right);let m2=release_outstate<Cell>(m1,again);"),217),
        ("take-before-commit", s.replace("let out=commit<Cell>(s2);","let out=s2;").replace("let (out1,v)=read_field<Cell>(out,.left);","let out1=out;let v=0;"),217),
        ("release-live", s.replace("let (out2,x)=take_field<Cell>(out1,.left);","let out2=out1;let x=0;").replace("let (out3,y)=take_field<Cell>(out2,.right);","let out3=out2;let y=0;"),217),
        ("wrong-release-phase", s.replace("release_outstate<Cell>(m1,out3)","release_empty<Cell>(m1,out3)").replace("use alloc::typed::release_outstate;","use alloc::typed::release_empty;"),217),
        ("wrong-concrete-outstate", d.replace("read_field<Other>(live_b,.right)","read_field<Cell>(live_b,.right)"),217),
        ("active-read-pair-wildcard", s.replace("let (out1,v)=read_field<Cell>(out,.left);","let (_,v)=read_field<Cell>(out,.left);let out1=out;"),218),
        ("reuse-pre-read-alias", s.replace("let (out2,x)=take_field<Cell>(out1,.left);","let (again,w)=read_field<Cell>(out,.right);let (out2,x)=take_field<Cell>(again,.left);"),218),
        ("nominal-outstate-boundary", s.replace("fn main()","use alloc::typed::Outstate;struct Holder{s:Outstate<Cell>}fn hide(x:Holder)->Holder{return x;}fn main()"),218),
    ]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    for marker,profile in (("@typed-copy","release"),("@typed-copy-dbg","debug")):
        for name,source in positive_cases().items():
            r=actual(args.command,bundle(marker,source.encode(),[BASE]))
            assert r.returncode==0 and r.stdout,(name,profile,r.returncode,r.stderr,len(r.stdout))
            out=args.output/f"native-live-{name}-{profile}.wasm"
            with out.open("xb") as f:
                f.write(r.stdout)
            subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(out)],check=True)
            print(f"{name} {profile}: {out.stat().st_size} B")
        for name,source,expected in negative_cases():
            r=actual(args.command,bundle(marker,source.encode(),[BASE]))
            assert r.returncode!=0 and not r.stdout,(name,profile,r)
            status=int(r.stderr.strip())&1023
            assert status==expected,(name,profile,status,expected)
            print(f"{name} {profile}: status={status} published=0")
    simple=fixture("native-typed-commit.nk")
    fake=simple.replace("fn main()","#[host(typed_read_word)]extern fn forged(s:u64,x:u64)->u64;fn main()")
    for marker in ("@typed-copy","@typed-copy-dbg"):
        result=actual(args.command,bundle(marker,fake.encode(),[BASE]))
        assert result.returncode!=0 and not result.stdout and int(result.stderr.strip())&1023==154
        print(f"untrusted typed read {marker}: status=154 published=0")
    for marker,modules,expected in (("",[BASE],114),("@typed-owner",[BASE,OWNER],108)):
        result=actual(args.command,bundle(marker,simple.encode(),modules))
        assert result.returncode!=0 and not result.stdout and int(result.stderr.strip())&1023==expected
        print(f"unauthorized mode {marker!r}: status={expected} published=0")
    print("NATIVE_TYPED_LIVE_SOURCE_GREEN")


if __name__=="__main__":
    main()

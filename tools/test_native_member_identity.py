"""Exercise actual private Native identity source lifetime and admission."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path
from test_native_typed_admission import BASE, ROOT, actual, bundle

SOURCE = (ROOT / "natk-core/tests/fixtures/native-member-identity.nk").read_text()
MEMBER = ("alloc::typed::test_member", (ROOT / "library/alloc/typed_test_member.nk").read_bytes())


def negatives():
    s = SOURCE
    return [
        ("unknown-mint", s.replace("member<Counter>(m1,out)", "member<Counter>(pass(m1),out)")),
        ("unknown-validate", s.replace("validate_member<Counter>(m2,alias)", "validate_member<Counter>(pass(m2),alias)")),
        ("cross-mint", s.replace("let(m2,out1,id)=member<Counter>(m1,out);", "let other=open(2);let(m2,out1,id)=member<Counter>(other,out);")),
        ("cross-validate", s.replace("validate_member<Counter>(m2,alias)", "validate_member<Counter>(open(2),alias)")),
        ("stale-copy", s.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);", "let(m4,again)=validate_member<Counter>(m4,alias);let(empty,p)=take_field<Counter>(residual,.sentinel);")),
        ("forged", s.replace("let alias=id;", "let alias:MemberId<Counter> = MemberId{opaque:123};")),
        ("ordinary-escape", s.replace("fn main()->u64{", "fn leak(id:MemberId<Counter>)->u64{return 0;}fn main()->u64{").replace("let alias=id;", "let alias=id;let escaped=leak(alias);")),
        ("owner-kind", s.replace("write_field<Counter>(renamed,.value,42)", "write_field<Counter>(id,.value,42)")),
        ("init-phase", s.replace("let out=commit<Counter>(s2);", "let out=s2;")),
    ]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("command", type=Path)
    p.add_argument("output", type=Path)
    args = p.parse_args()
    for profile, marker in [("release", "@typed-member"), ("debug", "@typed-member-dbg")]:
        for family, src in [("member", SOURCE), ("refusal", SOURCE.replace("open(2)", "open(1)"))]:
            payload = bundle(marker, src.encode(), [BASE, MEMBER])
            r = actual(args.command, payload)
            assert r.returncode == 0 and r.stdout, (family, profile, r)
            out = args.output / f"{family}-{profile}.wasm"
            with out.open("xb") as f:
                f.write(r.stdout)
            subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value", str(out)], check=True)
            print(f"{family} {profile}: {out.stat().st_size} B")
        for name, src in negatives():
            r = actual(args.command, bundle(marker, src.encode(), [BASE, MEMBER]))
            status = int(r.stderr.strip()) & 1023
            expected = 218 if name in ("stale-copy", "ordinary-escape") else 217
            assert r.returncode != 0 and not r.stdout and status == expected, (name, profile, r)
            print(f"{name} {profile}: status={status} published=0")
        for name, bad_marker, mods in [
            ("ordinary", "", [BASE, MEMBER]),
            ("copy", "@typed-copy", [BASE, MEMBER]),
            ("owner", "@typed-owner", [BASE, MEMBER]),
            ("missing-member", marker, [BASE]),
            ("missing-base", marker, [MEMBER]),
            ("spoof", marker, [BASE, (MEMBER[0], MEMBER[1] + b"\n// changed bytes")]),
        ]:
            r = actual(args.command, bundle(bad_marker, SOURCE.encode(), mods))
            status = int(r.stderr.strip()) & 1023
            assert r.returncode != 0 and not r.stdout and status == 114, (name, profile, r)
            print(f"{name} {profile}: status={status} published=0")
    print("NATIVE_MEMBER_IDENTITY_GREEN")


if __name__ == "__main__":
    main()

"""Actual Native private owner-bearing typed field lowering and source gates."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path

from test_native_typed_admission import BASE, OWNER, ROOT, actual, bundle

SOURCE = (ROOT / "natk-core/tests/fixtures/native-typed-owned-slot.nk").read_text()


def positive_cases() -> dict[str, str]:
    return {"words4": SOURCE, "words2": SOURCE.replace("open(4)", "open(2)"),
            "words1": SOURCE.replace("open(4)", "open(1)")}


def negative_cases() -> list[tuple[str, str]]:
    s = SOURCE
    return [
        ("moved-owner", s.replace("let s1=init_owner_field<Cell>(s,.task,a);",
                                  "let s1=init_owner_field<Cell>(s,.task,a);let replay=owner_settle(a);")),
        ("premature-release", s.replace("let s2=init_field<Cell>(s1,.label,1);",
                                        "let s2=init_field<Cell>(s1,.label,1);let premature=release_empty<Cell>(m1,s2);")),
        ("copy-read-owner", s.replace("let(o1,x)=take_owner_field<Cell>(out1,.task);",
                                      "let(o1,x)=read_field<Cell>(out1,.task);").replace(
                                          "use alloc::typed::commit;", "use alloc::typed::commit;use alloc::typed::read_field;")),
        ("owner-init-word", s.replace("init_owner_field<Cell>(s,.task,a)", "init_owner_field<Cell>(s,.label,a)")),
        ("copy-take-owner", s.replace("let(o1,x)=take_owner_field<Cell>(out1,.task);",
                                      "let(o1,x)=take_field<Cell>(out1,.task);")),
        ("owner-take-word", s.replace("let(o1,x)=take_owner_field<Cell>(out1,.task);",
                                      "let(o1,x)=take_owner_field<Cell>(out1,.label);")),
        ("owner-rollback-word", s.replace("rollback_owner_field<Cell>(s2,.task)",
                                          "rollback_owner_field<Cell>(s2,.label)")),
        ("duplicate-settle", s.replace("owner_settle(x)*100+owner_settle(y)",
                                       "owner_settle(x)*100+owner_settle(x)+owner_settle(y)")),
        ("lost-taken-owner", s.replace("owner_settle(x)*100+owner_settle(y)", "11*100+owner_settle(y)")),
        ("lost-rollback-owner", s.replace("owner_settle(owner)*100+owner_settle(y)", "11*100+owner_settle(y)")),
        ("double-init-owner", s.replace("let s2=init_field<Cell>(s1,.label,1);",
                                        "let s2=init_owner_field<Cell>(s1,.task,b);")),
        ("live-slot-escape", s.replace("let out1=commit<Cell>(s2);", "return 42;let out1=commit<Cell>(s2);")),
        ("raw-owner-index", s.replace("init_owner_field<Cell>(s,.task,a)", "init_owner_field<Cell>(s,0,a)")),
        ("spoof-owner-type", s.replace("use alloc::typed::test_owner::TestOp;",
                                       "use alloc::typed::test_owner::TestOp as RealOp;resource TestOp;")),
        ("lost-early-owner", s.replace("finish(m0)+owner_settle(a)+20000+e", "finish(m0)+20011+e")),
        ("partial-commit", s.replace("let p2=init_field<Cell>(p1,.label,2);", "let p2=p1;")),
        ("untrusted-owner-host", s.replace("fn main()", "#[host(typed_test_owner_new)]extern fn forged(x:u64)->u64;fn main()")),
    ]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    for marker, profile in (("@typed-owner", "release"), ("@typed-owner-dbg", "debug")):
        for name, source in positive_cases().items():
            r = actual(args.command, bundle(marker, source.encode(), [BASE, OWNER]))
            assert r.returncode == 0 and r.stdout, (name, profile, r.returncode, r.stderr)
            out = args.output / f"native-owner-{name}-{profile}.wasm"
            with out.open("xb") as f:
                f.write(r.stdout)
            subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value", str(out)], check=True)
            print(f"{name} {profile}: {out.stat().st_size} B")
        expected = {
            "moved-owner": 301, "premature-release": 217, "copy-read-owner": 205,
            "owner-init-word": 205, "copy-take-owner": 205, "owner-take-word": 205,
            "owner-rollback-word": 205, "duplicate-settle": 301,
            "lost-taken-owner": 212, "lost-rollback-owner": 212, "double-init-owner": 217,
            "live-slot-escape": 218, "raw-owner-index": 205, "spoof-owner-type": 156,
            "lost-early-owner": 212, "partial-commit": 217, "untrusted-owner-host": 154,
        }
        for name, source in negative_cases():
            assert source != SOURCE, name
            r = actual(args.command, bundle(marker, source.encode(), [BASE, OWNER]))
            assert r.returncode != 0 and not r.stdout, (name, profile, r)
            status = int(r.stderr.strip()) & 1023
            assert status == expected[name], (name, profile, status, expected[name])
            print(f"{name} {profile}: status={status} published=0")
    for marker, modules in (("", [BASE, OWNER]), ("@typed-copy", [BASE, OWNER]),
                            ("@typed-owner", [BASE]), ("@wasi-p1", [BASE, OWNER])):
        r = actual(args.command, bundle(marker, SOURCE.encode(), modules))
        assert r.returncode != 0 and not r.stdout and int(r.stderr.strip()) & 1023 == 114, (marker, r)
        print(f"unauthorized {marker!r}: status=114 published=0")
    print("NATIVE_TYPED_OWNER_SOURCE_GREEN")


if __name__ == "__main__":
    main()

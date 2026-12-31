"""Actual private region-root dependency proof, not public lifetime syntax."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path
from test_native_member_identity import SOURCE, BASE, MEMBER, actual, bundle
from test_native_member_copy_join import cross_control


def unknown_return():
    return (SOURCE.replace("let renamed=out1;", "let unproven=pass(m3);let late=id;let renamed=out1;")
            .replace("let(m4,second)=validate_member<Counter>(m3,id);", "let second:u64=1;")
            .replace("release_outstate<Counter>(m4,empty)", "release_outstate<Counter>(unproven,empty)"))


def pending_close():
    s = (SOURCE.replace("let renamed=out1;", "let pending=close(m3);let late=id;match pending{Closing::Closed=>{return 999;},Closing::Busy(restored)=>{let renamed=out1;")
         .replace("validate_member<Counter>(m3,id)", "validate_member<Counter>(restored,id)"))
    point = s.rfind("        },")
    return s[:point] + " },}\n" + s[point:]


def cross_root_control():
    return (cross_control()
            .replace("let(other_residual,ov)=take_field<Counter>(other_slot,.value);",
                     "let(other_manager,probe)=validate_member<Counter>(m3,other_id);let(other_residual,ov)=take_field<Counter>(other_slot,.value);")
            .replace("release_outstate<Counter>(m3,other_empty)", "release_outstate<Counter>(other_manager,other_empty)"))


def programs():
    s = SOURCE
    return [
        ("renamed", s.replace("let alias=id;", "let manager=m2;let alias=id;")
         .replace("validate_member<Counter>(m2,alias)", "validate_member<Counter>(manager,alias)")),
        ("owner-tuple", s.replace("let alias=id;", "let owner_pair:(Memory,u64)=(m2,7);let alias=id;let(manager,stamp)=owner_pair;")
         .replace("validate_member<Counter>(m2,alias)", "validate_member<Counter>(manager,alias)")),
        ("unrelated-close", s.replace("let alias=id;",
             "let other=open(2);let pending=close(other);match pending{Closing::Closed=>{let closed:u64=0;},Closing::Busy(returned)=>{let c=finish(returned);},}let alias=id;")),
        ("two-domains", cross_root_control()),
    ]


def negatives():
    return [
        ("unknown-return", unknown_return(), 218, b"id"),
        ("pending-close", pending_close(), 218, b"id"),
        ("wrong-origin", cross_root_control().replace("validate_member<Counter>(m3,other_id)", "validate_member<Counter>(m3,id)"), 217, None),
        ("stale-allocation", SOURCE.replace("let(empty,p)=take_field<Counter>(residual,.sentinel);", "let late=id;let(empty,p)=take_field<Counter>(residual,.sentinel);"), 218, b"id"),
    ]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("command", type=Path)
    p.add_argument("output", type=Path)
    args = p.parse_args()
    for profile, marker in [("release", "@typed-member"), ("debug", "@typed-member-dbg")]:
        for name, src in programs():
            data = bundle(marker, src.encode(), [BASE, MEMBER])
            r = actual(args.command, data)
            if r.returncode:
                packed = int(r.stderr.strip())
                a, z = (packed >> 10) & 134217727, (packed >> 37) & 134217727
                print(name, profile, packed & 1023, data[a:z], flush=True)
            assert r.returncode == 0 and r.stdout, (name, profile, r)
            out = args.output / f"{name}-{profile}.wasm"
            with out.open("xb") as f:
                f.write(r.stdout)
            subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value", str(out)], check=True)
            print(name, profile, out.stat().st_size, "B", flush=True)
        for name, src, expected, span in negatives():
            data = bundle(marker, src.encode(), [BASE, MEMBER])
            r = actual(args.command, data)
            packed = int(r.stderr.strip())
            status = packed & 1023
            a, z = (packed >> 10) & 134217727, (packed >> 37) & 134217727
            print(name, profile, status, data[a:z], "published", len(r.stdout), flush=True)
            assert r.returncode and not r.stdout and status == expected and (span is None or span == data[a:z]), (name, profile, r)
    print("NATIVE_MEMBER_REGION_ROOT_GREEN")


if __name__ == "__main__":
    main()

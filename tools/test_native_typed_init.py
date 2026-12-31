"""Require real Native source init/rollback with exact field proof."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path

from test_native_typed_admission import BASE, ROOT, actual, bundle

FIXTURE = ROOT / "natk-core/tests/fixtures/native-typed-init-rollback.nk"
TWO_SLOTS = ROOT / "natk-core/tests/fixtures/native-typed-init-two-slots.nk"


def actual_cases() -> dict[str, tuple[str, list[tuple[str, bytes]]]]:
    source = FIXTURE.read_text()
    slots = TWO_SLOTS.read_text()
    def fixture(name: str) -> str:
        return (FIXTURE.parent / name).read_text()
    return {
        "one": (source, [BASE]),
        "two": (fixture("native-typed-init-two-fields.nk"), [BASE]),
        "tuple": (fixture("native-typed-init-tuple-move.nk"), [BASE]),
        "branch": (fixture("native-typed-init-terminal-branch.nk"), [BASE]),
        "joined": (fixture("native-typed-init-joined-shadow.nk"), [BASE]),
        "refusal": (source.replace("open(2)", "open(1)"), [BASE]),
        "same-type-slots": (slots, [BASE]),
        "distinct-type-slots": (fixture("native-typed-init-distinct-types.nk"), [BASE]),
        "second-refusal": (slots.replace("open(4)", "open(2)"), [BASE]),
        "imported-public-field": (fixture("native-typed-init-imported-field.nk"),
                                  [BASE, ("model", b"pub struct Cell{left:u64,pub right:u64}")]),
    }


def negatives() -> list[tuple[str, str, list[tuple[str, bytes]], int]]:
    s = FIXTURE.read_text()
    slot = TWO_SLOTS.read_text()
    variants = [
        ("double-init", s.replace("let (s2,n)=rollback_field<Cell>(s1,.left);",
                                  "let again=init_field<Cell>(s1,.left,1);let (s2,n)=rollback_field<Cell>(again,.left);"), 217),
        ("uninitialized-field", s.replace("rollback_field<Cell>(s1,.left)", "rollback_field<Cell>(s1,.right)"), 217),
        ("rollback-before-init", s.replace("let s1=init_field<Cell>(s0,.left,42);", "let s1=s0;"), 217),
        ("release-nonempty", s.replace("let (s2,n)=rollback_field<Cell>(s1,.left);","let s2=s1;let n=42;"), 217),
        ("raw-field-index", s.replace("init_field<Cell>(s0,.left,42)", "init_field<Cell>(s0,0,42)"), 205),
        ("absent-field", s.replace("init_field<Cell>(s0,.left,42)", "init_field<Cell>(s0,.absent,42)"), 204),
        ("standalone-selector", s.replace("let s1=init_field", "let erased=.left;let s1=init_field"), 220),
        ("ordinary-escape", s.replace("let (s2,n)=rollback_field<Cell>(s1,.left);",
                                     "let hidden=hide(s1);let (s2,n)=rollback_field<Cell>(hidden,.left);")
                            .replace("fn main()", "use alloc::typed::InitSlot;fn hide(s:InitSlot<Cell>)->InitSlot<Cell>{return s;}fn main()"), 218),
        ("drop-live", s.replace("let (s2,n)=rollback_field<Cell>(s1,.left);",
                               "let hidden=(s1,42);return 42;let (s2,n)=rollback_field<Cell>(s1,.left);"), 218),
        ("inconsistent-join", s.replace("let m2=release_empty<Cell>(m1,s2);return finish(m2)+n;",
                                       "if n==42{let m2=release_empty<Cell>(m1,s2);let x=finish(m2);}return 0;"), 219),
        ("short-circuit", s.replace("let m2=release_empty<Cell>(m1,s2);return finish(m2)+n;",
                                   "let conditional=false&&finish(release_empty<Cell>(m1,s2))==0;return n;"), 219),
        ("unchecked-remainder", s.replace("return finish(m2)+n;", "return finish(m2)+n;let dead:u64=0;"), 220),
        ("moved-slot", s.replace("let (s2,n)=rollback_field<Cell>(s1,.left);",
                                "let (s2,n)=rollback_field<Cell>(s1,.left);let (s3,k)=rollback_field<Cell>(s1,.left);"), 218),
        ("other-slot-bit", slot.replace("rollback_field<Cell>(b1,.right)", "rollback_field<Cell>(b1,.left)"), 217),
        ("active-tuple-wildcard", s.replace("let (s2,n)=rollback_field<Cell>(s1,.left);",
            "let pair:(InitSlot<Cell>,u64)=(s1,0);let (_,plain)=pair;let (s2,n)=rollback_field<Cell>(s1,.left);")
            .replace("use alloc::typed::Memory;", "use alloc::typed::Memory;use alloc::typed::InitSlot;"), 218),
        ("nominal-slot-boundary", s.replace("fn main()",
            "use alloc::typed::InitSlot;struct Holder{s:InitSlot<Cell>}fn hide(x:Holder)->Holder{return x;}fn main()"), 218),
        ("wrong-T-slot", slot.replace("struct Cell{left:u64,right:u64}", "struct Cell{left:u64,right:u64}struct Other{left:u64,right:u64}")
            .replace("reserve<Cell>(m1)", "reserve<Other>(m1)")
            .replace("rollback_field<Cell>(b1,.right)", "rollback_field<Other>(b1,.right)")
            .replace("release_empty<Cell>(m3,b2)", "release_empty<Other>(m3,b2)"), 217),
    ]
    result = [(name, changed, [BASE], expected) for name, changed, expected in variants]
    imported = s.replace("struct Cell{left:u64,right:u64}", "use model::Cell;")
    result.append(("private-field", imported, [BASE, ("model", b"pub struct Cell{left:u64,pub right:u64}")], 206))
    return result


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    for marker, profile in (("@typed-copy", "release"), ("@typed-copy-dbg", "debug")):
        for name, (source, modules) in actual_cases().items():
            result = actual(args.command, bundle(marker, source.encode(), modules))
            assert result.returncode == 0 and result.stdout, (
                name, profile, result.returncode, result.stderr, len(result.stdout))
            out = args.output / f"native-init-{name}-{profile}.wasm"
            with out.open("xb") as file:
                file.write(result.stdout)
            subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value",
                            str(out)], check=True)
            print(f"{name} {profile}: {out.stat().st_size} B")
        for name, source, modules, expected in negatives():
            result = actual(args.command, bundle(marker, source.encode(), modules))
            assert result.returncode != 0 and not result.stdout, (name, profile, result)
            status = int(result.stderr.strip()) & 1023
            assert status == expected, (name, profile, status, expected)
            print(f"{name} {profile}: status={status} published=0")
    for marker in ("", "@core-debug", "@core-release", "@wasi-p1"):
        ordinary = actual(args.command, bundle(marker, b"fn main()->u64{let erased=.left;return 42;}", []))
        assert ordinary.returncode != 0 and not ordinary.stdout, (marker, ordinary)
        expected = 108 if marker == "@wasi-p1" else 205
        assert int(ordinary.stderr.strip()) & 1023 == expected, ordinary.stderr
        print(f"ordinary selector {marker!r}: published=0")
    marker_type = b"struct Cell{left:u64}fn misuse(x:FieldSelector<Cell>)->u64{return 42;}fn main()->u64{return 42;}"
    ordinary = actual(args.command, bundle("", marker_type, []))
    assert ordinary.returncode != 0 and not ordinary.stdout
    assert int(ordinary.stderr.strip()) & 1023 == 137, ordinary.stderr
    print("ordinary marker type: status=137 published=0")
    print("NATIVE_INIT_ROLLBACK_SOURCE_GREEN")


if __name__ == "__main__":
    main()

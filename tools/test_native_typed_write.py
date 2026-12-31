"""Require actual private Native live Copy-field writes and owner/phase gates."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path

from test_native_typed_admission import BASE, OWNER, ROOT, actual, bundle

SOURCE = (ROOT / "natk-core/tests/fixtures/native-typed-live-write.nk").read_text()
OWNER_SOURCE = (ROOT / "natk-core/tests/fixtures/native-typed-owned-slot.nk").read_text()


def negative_cases() -> list[tuple[str, str, int]]:
    s = SOURCE
    return [
        ("moved-owner", s.replace("write_field<Counter>(live1,.value,v+1)",
                                  "write_field<Counter>(live,.value,v+1)"), 218),
        ("init-phase", s.replace("let live=commit<Counter>(s2);",
                                 "let live=write_field<Counter>(s2,.value,42);"), 217),
        ("residual-phase", s.replace("let (empty,y)=take_field<Counter>(residual,.sentinel);",
                                     "let after=write_field<Counter>(residual,.sentinel,42);let (empty,y)=take_field<Counter>(after,.sentinel);"), 217),
        ("raw-selector", s.replace("write_field<Counter>(live1,.value,v+1)",
                                    "write_field<Counter>(live1,0,v+1)"), 205),
        ("unknown-selector", s.replace("write_field<Counter>(live1,.value,v+1)",
                                        "write_field<Counter>(live1,.unknown,v+1)"), 204),
        ("wrong-layout", s.replace("struct Counter{value:u64,sentinel:u64}",
                                   "struct Counter{value:u64,sentinel:u64}struct Other{value:u64,sentinel:u64}").replace(
                                       "write_field<Counter>(live1,.value,v+1)", "write_field<Other>(live1,.value,v+1)"), 156),
        ("forged-role", s.replace("fn main()",
                                  "#[host(typed_write_word)]extern fn forged(v:u64)->u64;fn main()"), 154),
    ]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    for marker, profile in (("@typed-copy", "release"), ("@typed-copy-dbg", "debug")):
        for budget in (2, 1):
            source = SOURCE.replace("open(2)", f"open({budget})")
            result = actual(args.command, bundle(marker, source.encode(), [BASE]))
            assert result.returncode == 0 and result.stdout, (budget, profile, result)
            out = args.output / f"native-write-{budget}-{profile}.wasm"
            with out.open("xb") as f:
                f.write(result.stdout)
            subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value", str(out)], check=True)
            print(f"budget{budget} {profile}: {out.stat().st_size} B")
        for name, source, expected in negative_cases():
            assert source != SOURCE
            result = actual(args.command, bundle(marker, source.encode(), [BASE]))
            status = int(result.stderr.strip()) & 1023
            assert result.returncode != 0 and not result.stdout and status == expected, (name, profile, status, expected)
            print(f"{name} {profile}: status={status} published=0")
    owner = OWNER_SOURCE.replace("use alloc::typed::commit;", "use alloc::typed::commit;use alloc::typed::write_field;").replace(
        "let out1=commit<Cell>(s2);", "let initial=commit<Cell>(s2);let out1=write_field<Cell>(initial,.task,42);")
    for marker in ("@typed-owner", "@typed-owner-dbg"):
        result = actual(args.command, bundle(marker, owner.encode(), [BASE, OWNER]))
        assert result.returncode != 0 and not result.stdout and int(result.stderr.strip()) & 1023 == 205, (marker, result)
        print(f"Copy write owner field {marker}: status=205 published=0")
    for marker in ("", "@wasi-p1"):
        result = actual(args.command, bundle(marker, SOURCE.encode(), [BASE]))
        assert result.returncode != 0 and not result.stdout and int(result.stderr.strip()) & 1023 == 114, (marker, result)
        print(f"unauthorized mode {marker!r}: status=114 published=0")
    print("NATIVE_TYPED_LIVE_WRITE_SOURCE_GREEN")


if __name__ == "__main__":
    main()

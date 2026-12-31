"""Require real Native compilation of the private typed reserve source."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path

from test_native_typed_admission import BASE, ROOT, actual, bundle

FIXTURE = ROOT / "natk-core/tests/fixtures/native-typed-reserve.nk"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    source = FIXTURE.read_text()
    for marker, profile in (("@typed-copy", "release"),
                            ("@typed-copy-dbg", "debug")):
        for budget in (1, 2):
            fixture = source.replace("open(1)", f"open({budget})").encode()
            result = actual(args.command, bundle(marker, fixture, [BASE]))
            assert result.returncode == 0 and result.stdout, (
                profile, budget, result.returncode, result.stderr, len(result.stdout)
            )
            out = args.output / f"native-{profile}-{budget}.wasm"
            with out.open("xb") as f:
                f.write(result.stdout)
            subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value",
                            str(out)], check=True)
            print(f"{profile} budget{budget}: validated {out.stat().st_size} bytes")
    # Different canonical modules export the same nominal spelling. Their
    # distinct actual widths/offsets must survive independent specialization.
    imported = source.replace(
        "struct Cell{value:u64}\nstruct Other{value:u64}",
        "use first::Cell;\nuse second::Cell as Other;",
    )
    assert imported != source
    modules = [BASE, ("first", b"pub struct Cell{value:u64}"),
               ("second", b"pub struct Cell{first:u64,second:u64}")]
    for marker, profile in (("@typed-copy", "release"),
                            ("@typed-copy-dbg", "debug")):
        for budget in (2, 3):
            fixture = imported.replace("open(1)", f"open({budget})").encode()
            result = actual(args.command, bundle(marker, fixture, modules))
            assert result.returncode == 0 and result.stdout, (
                profile, budget, result.returncode, result.stderr, len(result.stdout)
            )
            out = args.output / f"native-imported-{profile}-{budget}.wasm"
            with out.open("xb") as f:
                f.write(result.stdout)
            subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value",
                            str(out)], check=True)
            print(f"imported {profile} budget{budget}: validated {out.stat().st_size} bytes")
    # Exact typed ownership/type checking must reject the modified source,
    # not merely hit the earlier private request admission gate.
    wrong = source.replace("release_empty<Cell>(", "release_empty<Other>(")
    lost = source.replace(
        "let m4=release_empty<Cell>(m3,slot);return finish(m4)+10000;",
        "return finish(m3)+10000;",
    )
    duplicated = source.replace(
        "return finish(m4)+10000;",
        "let m5=release_empty<Cell>(m4,slot);return finish(m5)+10000;",
    )
    bad_layout = source.replace("struct Other{value:u64}", "resource Other;")
    lost_memory = source.replace("return finish(m4)+10000;", "return 10000;")
    for name, modified in (("wrong-T", wrong), ("lost-slot", lost),
                           ("duplicated-slot", duplicated), ("bad-layout", bad_layout),
                           ("lost-memory", lost_memory)):
        assert modified != source
        for marker in ("@typed-copy", "@typed-copy-dbg"):
            result = actual(args.command, bundle(marker, modified.encode(), [BASE]))
            assert result.returncode != 0 and not result.stdout, (name, marker, result)
            status = int(result.stderr.strip()) & 1023
            assert status >= 130 and status != 108, (name, marker, status)
            print(f"{name} {marker}: status={status} published=0")
    for declaration in (
        b"#[host(typed_domain_open)]extern fn fake(x:u64)->u64;",
        b"#[host(source_close)]extern fn unauthorized(x:u64);",
    ):
        result = actual(args.command, bundle("@typed-copy", declaration + source.encode(), [BASE]))
        assert result.returncode != 0 and not result.stdout, result
        assert int(result.stderr.strip()) & 1023 == 154, result.stderr
        print("untrusted non-generic host: status=154 published=0")
    for marker in ("", "@core-release", "@wasi-p1"):
        result = actual(args.command, bundle(marker, source.encode(), [BASE]))
        assert result.returncode != 0 and not result.stdout and int(result.stderr.strip()) & 1023 == 114
    print("NATIVE_TYPED_RESERVE_SOURCE_GREEN")



if __name__ == "__main__":
    main()

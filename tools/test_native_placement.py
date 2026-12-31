"""Compile actual single-source logical placement variants with Native."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path

from test_native_typed_admission import BASE, ROOT, actual, bundle

SOURCE = (ROOT / "natk-core/tests/fixtures/native-placement-increment.nk").read_text()


def negative_cases() -> list[tuple[str, str, int]]:
    s = SOURCE
    return [
        ("new-value", s.replace("return state;", "return Counter{value:42,sentinel:73};"), 218),
        ("moved-input", s.replace("let updated=increment(out);",
                                  "let updated=increment(out);let second=increment(out);"), 218),
        ("init-phase", s.replace("let out=commit<Counter>(s2);", "let out=s2;"), 218),
        ("two-params-wrong-origin", s.replace("fn increment(x:Counter)", "fn increment(x:Counter,y:Counter)").replace(
            "increment(Counter{value:41,sentinel:19})", "increment(Counter{value:41,sentinel:19},Counter{value:0,sentinel:0})").replace(
            "increment(out)", "increment(Counter{value:0,sentinel:0},out)"), 218),
        ("wrong-logical", s.replace("struct Counter{value:u64,sentinel:u64}",
                                      "struct Counter{value:u64,sentinel:u64}struct Other{value:u64,sentinel:u64}").replace(
            "fn increment(x:Counter)->Counter", "fn increment(x:Other)->Other").replace(
            "increment(Counter{value:41,sentinel:19})", "increment(Other{value:41,sentinel:19})"), 218),
        ("readonly", s.replace("let mut state=x;", "let state=x;"), 205),
        ("replace-whole", s.replace("state.value=state.value+1;", "state=Counter{value:42,sentinel:73};"), 218),
        ("residual", s.replace("let updated=increment(out);",
                                "let(residual0,first)=take_field<Counter>(out,.value);let updated=increment(residual0);"), 218),
    ]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    s = SOURCE
    identity = s.replace("let mut state=x;\n    state.value=state.value+1;\n    return state;", "return x;")
    ordinary = s[s.index("struct Counter"):s.index("fn finish")] + (
        "fn main()->u64{let x=increment(Counter{value:41,sentinel:19});return x.value;}")
    twice = s.replace("let updated=increment(out);", "let once=increment(out);let updated=increment(once);")
    for profile, marker, plain in (("release", "@typed-copy", ""), ("debug", "@typed-copy-dbg", "@core-debug")):
        for name, source, mode, modules in (
            ("placement", s, marker, [BASE]),
            ("refusal", s.replace("open(2)", "open(1)"), marker, [BASE]),
            ("twice", twice, marker, [BASE]),
            ("identity", identity, marker, [BASE]),
            ("ordinary", ordinary, plain, []),
        ):
            result = actual(args.command, bundle(mode, source.encode(), modules))
            assert result.returncode == 0 and result.stdout, (name, profile, result)
            out = args.output / f"{name}-{profile}.wasm"
            with out.open("xb") as f:
                f.write(result.stdout)
            subprocess.run(["wasm-tools", "validate", "--features=wasm1,multi-value", str(out)], check=True)
            print(f"{name} {profile}: {out.stat().st_size} B")
        for name, source, expected in negative_cases():
            assert source != s
            result = actual(args.command, bundle(marker, source.encode(), [BASE]))
            status = int(result.stderr.strip()) & 1023
            assert result.returncode != 0 and not result.stdout and status == expected, (name, profile, status, expected)
            print(f"{name} {profile}: status={status} published=0")
    for marker in ("", "@wasi-p1"):
        result = actual(args.command, bundle(marker, s.encode(), [BASE]))
        assert result.returncode != 0 and not result.stdout and int(result.stderr.strip()) & 1023 == 114
        print(f"unauthorized {marker!r}: status=114 published=0")
    print("NATIVE_PLACEMENT_SOURCE_GREEN")


if __name__ == "__main__":
    main()

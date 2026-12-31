"""Exercise the actual packaged Natk Native compiler's private request gate."""
from __future__ import annotations

import argparse
import subprocess
from pathlib import Path

from bundle_bootstrap import frame

ROOT = Path(__file__).resolve().parents[1]
BASE = ("alloc::typed", (ROOT / "library/alloc/typed.nk").read_bytes())
OWNER = ("alloc::typed::test_owner", (ROOT / "library/alloc/typed_test_owner.nk").read_bytes())
SIMPLE = b"fn main()->u64{return 42;}"
UNKNOWN = b"extern fn unknown<T>(x:T)->T;fn main()->u64{return 42;}"
COPY_ROOT = b"use alloc::typed::reserve;fn main()->u64{return 42;}"
OWNER_ROOT = b"use alloc::typed::test_owner::owner_new;fn main()->u64{return 42;}"


def bundle(marker: str, source: bytes, modules: list[tuple[str, bytes]]) -> bytes:
    return frame(marker, source) + b"".join(frame(path, data) for path, data in modules)


def actual(command: Path, payload: bytes) -> subprocess.CompletedProcess[bytes]:
    return subprocess.run(
        ["wasmtime", "run", str(command)],
        input=payload,
        capture_output=True,
        check=False,
    )


def gate(command: Path, name: str, marker: str, source: bytes,
         modules: list[tuple[str, bytes]], expected: int) -> None:
    result = actual(command, bundle(marker, source, modules))
    status = int(result.stderr.strip()) & 1023
    assert result.returncode != 0 and not result.stdout and status == expected, (
        name, result.returncode, result.stderr, len(result.stdout), expected
    )
    print(f"{name}: exact status={status} published=0")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", type=Path)
    parser.add_argument("output", type=Path, help="new ordinary scalar control artifact")
    args = parser.parse_args()
    command = args.command
    for marker in ("@typed-copy", "@typed-copy-dbg"):
        gate(command, "exact-copy", marker, COPY_ROOT, [BASE], 108)
    for marker in ("@typed-owner", "@typed-owner-dbg"):
        gate(command, "exact-owner", marker, OWNER_ROOT, [BASE, OWNER], 108)
    gate(command, "missing-base", "@typed-copy", SIMPLE, [], 114)
    gate(command, "missing-owner", "@typed-owner", SIMPLE, [BASE], 114)
    gate(command, "copy-owner-denied", "@typed-copy", SIMPLE, [BASE, OWNER], 114)
    gate(command, "duplicate-contract", "@typed-copy", SIMPLE, [BASE, BASE], 113)
    gate(command, "marker-in-module-path", "@typed-copy", SIMPLE, [BASE, ("@typed-owner", SIMPLE)], 114)
    gate(command, "near-owner-path", "@typed-owner", SIMPLE, [BASE, ("alloc::typed::test_ownerX", OWNER[1])], 112)
    gate(command, "owner-without-base", "@typed-owner", SIMPLE, [OWNER], 114)
    for entry in (BASE, OWNER):
        for index in (0, len(entry[1]) // 2, len(entry[1]) - 1):
            altered = bytearray(entry[1])
            altered[index] = ord("Y") if altered[index] == ord("X") else ord("X")
            bad = (entry[0], bytes(altered))
            entries = [bad, OWNER] if entry == BASE else [BASE, bad]
            gate(command, f"tampered-{entry[0]}-{index}", "@typed-owner", SIMPLE, entries, 114)
        extended = (entry[0], entry[1] + b"\n")
        gate(command, f"length-{entry[0]}", "@typed-owner", SIMPLE,
             [extended, OWNER] if entry == BASE else [BASE, extended], 114)
    gate(command, "wrong-module-path", "@typed-copy", SIMPLE, [("forged::typed", BASE[1])], 112)
    for marker, entries in (("", []), ("@typed-copy", [BASE]), ("@typed-owner", [BASE, OWNER])):
        gate(command, "untrusted-unused-generic-host", marker, UNKNOWN, entries, 112)
    for marker in ("", "@core-release", "@wasi-p1", "@typed-copy-bogus"):
        gate(command, "default-or-unknown-mode-denied", marker, SIMPLE, [BASE], 114)
    result = actual(command, bundle("", SIMPLE, []))
    assert result.returncode == 0 and result.stdout, result.stderr
    with args.output.open("xb") as f:
        f.write(result.stdout)
    subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(args.output)],check=True)
    measured = subprocess.run(["wasmtime","run","--invoke","_start",str(args.output)],
                              capture_output=True,check=True)
    assert measured.stdout.strip() == b"42", measured
    print("ordinary scalar actual result=42")
    print("NATIVE_TYPED_ADMISSION_ACTUAL_GREEN")


if __name__ == "__main__":
    main()

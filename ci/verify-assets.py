#!/usr/bin/env python3
"""Validate the source identities inside the five checked release archives."""
import hashlib
import json
import sys
import tomllib
import zipfile
from pathlib import Path

revision, version = sys.argv[1:]
sha = lambda data: hashlib.sha256(data).hexdigest()


def verify_tree(path, kind, target):
    with zipfile.ZipFile(path) as z:
        manifest=json.loads(z.read("BUILD.json"))
        assert (manifest["source_revision"],manifest["kind"],manifest["target"])==(revision,kind,target)
        assert set(z.namelist())==set(manifest["files_sha256"])|{"BUILD.json"}
        for name, digest in manifest["files_sha256"].items():
            assert sha(z.read(name))==digest, name
        if kind=="native-tools":
            suffix=".exe" if target.endswith("windows-msvc") else ""
            magic=b"MZ" if suffix else b"\x7fELF"
            for name in ("natk"+suffix,"natk-lsp"+suffix):
                assert z.read(name).startswith(magic), name
                if not suffix: assert (z.getinfo(name).external_attr>>16)&0o111, name
        else:
            assert "index.html" in z.namelist()
            snapshot=z.read("CI-SNAPSHOT.txt").decode()
            assert f"Compiler: {revision}\n" in snapshot and f"Book: {revision}\n" in snapshot


for target in ("x86_64-unknown-linux-gnu","x86_64-pc-windows-msvc"):
    verify_tree(Path(f"natk-tools-{target}-{revision}.zip"),"native-tools",target)
verify_tree(Path(f"natk-tutorial-{revision}.zip"),"tutorial-book","html")
with zipfile.ZipFile(f"natk-zed-extension-{version}-{revision}.zip") as z:
    expected={"natk/extension.toml","natk/extension.wasm","natk/grammars/natk.wasm",
              "natk/languages/natk/config.toml","natk/languages/natk/brackets.scm","natk/languages/natk/highlights.scm"}
    assert set(z.namelist())==expected
    manifest=tomllib.loads(z.read("natk/extension.toml").decode())
    assert manifest["id"]=="natk" and manifest["version"]==version
    assert manifest["grammars"]["natk"]["rev"]==revision
with zipfile.ZipFile(f"natk-playground-{revision}.zip") as z:
    prefix="NatkPlayground/"
    manifest=json.loads(z.read(prefix+"manifest.json"))
    assert set(z.namelist())=={prefix+name for name in manifest}|{prefix+"manifest.json"}
    for name,digest in manifest.items(): assert sha(z.read(prefix+name))==digest, name
    proof=json.loads(z.read(prefix+"compiler-proof.json"))
    compiler=z.read(prefix+"compiler.wasm")
    assert proof["revision"]==revision and proof["fixed_point_stages"]==[1,2,3]
    assert (proof["sha256"],proof["size"])==(sha(compiler),len(compiler))
print("All five archives embed the exact source commit and verified file identities.")

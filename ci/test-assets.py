#!/usr/bin/env python3
"""Synthetic unit fixtures for archive/release validation only, never publish."""
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path

root=Path(__file__).resolve().parents[1]
revision=subprocess.check_output(["git","-C",str(root),"rev-parse","HEAD"],text=True).strip()
version=tomllib.loads((root/"editors/zed/extension.toml.in").read_text())["version"]
sha=lambda b: hashlib.sha256(b).hexdigest()


def checksum(path):
    path.with_name(path.name+".sha256").write_text(f"{sha(path.read_bytes())}  {path.name}\n")


def run(*args, **kwargs):
    return subprocess.run(args,cwd=root,**kwargs)


with tempfile.TemporaryDirectory(prefix="natk-peripheral-fixture-") as d:
    work=Path(d)
    dist=work/"assets";dist.mkdir()
    for target in ("x86_64-unknown-linux-gnu","x86_64-pc-windows-msvc"):
        stage=work/target;stage.mkdir()
        suffix=".exe" if target.endswith("windows-msvc") else ""
        for name in ("natk","natk-lsp"):
            file=stage/(name+suffix)
            file.write_bytes((b"MZ" if suffix else b"\x7fELF")+b"synthetic verifier fixture only")
            file.chmod(0o755)
        run(sys.executable,"ci/archive.py","--source",str(stage),"--archive",
            str(dist/f"natk-tools-{target}-{revision}.zip"),"--revision",revision,
            "--kind","native-tools","--target",target,check=True)
    book=work/"book";book.mkdir()
    (book/"index.html").write_text("synthetic fixture only")
    (book/"CI-SNAPSHOT.txt").write_text(f"Compiler: {revision}\nBook: {revision}\n")
    book_zip=dist/f"natk-tutorial-{revision}.zip"
    run(sys.executable,"ci/archive.py","--source",str(book),"--archive",str(book_zip),
        "--revision",revision,"--kind","tutorial-book","--target","html",check=True)
    zed=dist/f"natk-zed-extension-{version}-{revision}.zip"
    with zipfile.ZipFile(zed,"x") as z:
        z.writestr("natk/extension.toml",f'id="natk"\nversion="{version}"\n[grammars.natk]\nrev="{revision}"')
        for name in ("extension.wasm","grammars/natk.wasm","languages/natk/config.toml","languages/natk/brackets.scm","languages/natk/highlights.scm"):
            z.writestr("natk/"+name,"synthetic fixture only")
    checksum(zed)
    playground=dist/f"natk-playground-{revision}.zip"
    compiler=b"synthetic verifier fixture only"
    files={"compiler.wasm":compiler,"compiler-proof.json":json.dumps(
        {"revision":revision,"sha256":sha(compiler),"size":len(compiler),"fixed_point_stages":[1,2,3]}).encode()}
    with zipfile.ZipFile(playground,"x") as z:
        for name,data in files.items(): z.writestr("NatkPlayground/"+name,data)
        z.writestr("NatkPlayground/manifest.json",json.dumps({name:sha(data) for name,data in files.items()}))
    checksum(playground)
    env={**os.environ,"GITHUB_SHA":revision}
    run("bash","ci/publish-peripheral.sh",str(dist),"--verify-only",env=env,check=True)
    # A correct outer checksum is not enough when inner source identity lies.
    book_zip.unlink();book_zip.with_name(book_zip.name+".sha256").unlink()
    wrong="0"*40 if revision!="0"*40 else "1"*40
    run(sys.executable,"ci/archive.py","--source",str(book),"--archive",str(book_zip),
        "--revision",wrong,"--kind","tutorial-book","--target","html",check=True)
    result=run("bash","ci/publish-peripheral.sh",str(dist),"--verify-only",env=env,
               stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    assert result.returncode!=0 and b"AssertionError" in result.stderr,"foreign revision not rejected"
    print("PASS: verify-only release set accepted correct identity and rejected wrong inner revision despite valid outer checksum")

#!/usr/bin/env python3
"""Package a deliberately prepared peripheral output directory, never a workspace."""
import argparse
import hashlib
import json
import re
import stat
import zipfile
from pathlib import Path


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--source",required=True,type=Path)
    p.add_argument("--archive",required=True,type=Path)
    p.add_argument("--revision",required=True)
    p.add_argument("--kind",required=True,choices=("native-tools","tutorial-book"))
    p.add_argument("--target",required=True)
    a=p.parse_args()
    if not re.fullmatch(r"[0-9a-f]{40}",a.revision):
        p.error("revision must be the full source commit SHA")
    root=a.source.resolve()
    checksum=a.archive.with_name(a.archive.name+".sha256")
    if (not a.source.is_dir() or a.source.is_symlink() or a.archive.exists()
            or checksum.exists() or a.archive.resolve().is_relative_to(root)):
        p.error("require a prepared directory and a new archive and checksum outside it")
    files=[]
    for path in sorted(root.rglob("*")):
        if path.is_symlink() or (not path.is_file() and not path.is_dir()):
            p.error(f"refusing nonregular output: {path}")
        if path.is_file(): files.append(path)
    if not files or (root/"BUILD.json").exists():
        p.error("empty prepared output or BUILD.json collision")
    hashes={path.relative_to(root).as_posix():hashlib.sha256(path.read_bytes()).hexdigest() for path in files}
    build=json.dumps({"source_revision":a.revision,"kind":a.kind,"target":a.target,
                      "files_sha256":hashes},indent=2,sort_keys=True).encode()+b"\n"
    with zipfile.ZipFile(a.archive,"x",zipfile.ZIP_DEFLATED,compresslevel=9) as z:
        def add(name,data,mode):
            info=zipfile.ZipInfo(name,date_time=(1980,1,1,0,0,0))
            info.create_system=3
            info.external_attr=(stat.S_IFREG|mode)<<16
            info.compress_type=zipfile.ZIP_DEFLATED
            z.writestr(info,data,compresslevel=9)
        for path in files:
            name=path.relative_to(root).as_posix()
            mode=0o755 if path.stat().st_mode&0o111 else 0o644
            add(name,path.read_bytes(),mode)
        add("BUILD.json",build,0o644)
    with zipfile.ZipFile(a.archive) as z:
        if z.testzip() is not None: raise ValueError("archive integrity failed")
    with checksum.open("x",encoding="ascii",newline="\n") as f:
        f.write(f"{hashlib.sha256(a.archive.read_bytes()).hexdigest()}  {a.archive.name}\n")
    print(f"Packed {len(files)} files and BUILD.json: {a.archive}")


if __name__=="__main__":
    main()

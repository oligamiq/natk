#!/usr/bin/env python3
"""Build the static playground from the explicitly supplied verified compiler."""
import argparse
import hashlib
import json
import shutil
import zipfile
from pathlib import Path

HERE=Path(__file__).resolve().parent
HASH="8034d4f37f2d674ffd5117f07300104ab6c9b9ce85bae9f56cafdc1149e3e322"
DEPENDENCIES={
    "wabt.js":("7feaef035667f3d9aa7bc7c04af11e3421b9398e5c445b900c5227cba4bb4105", "/usr/lib/x86_64-linux-gnu/nodejs/wabt/index.js"),
    "WABT-COPYRIGHT.txt":("7267278f7f9999acf1344bc14260544471fafefc8bda2351815d7532942b063e","/usr/share/doc/wabt/copyright"),
    "WABT-LICENSE.txt":("cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30","/usr/share/common-licenses/Apache-2.0"),
}
SOURCES=("index.html","style.css","app.mjs","syntax.mjs","bundle.mjs","compile.mjs","host.mjs","wasm.mjs","compile-worker.mjs","run-worker.mjs","wat-worker.js","serve.py","README.md","_headers")
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--compiler",required=True,type=Path)
    p.add_argument("--dist",required=True,type=Path)
    p.add_argument("--zip",type=Path,help="optional deterministic portable ZIP outside dist")
    p.add_argument("--wabt",type=Path,default=Path(DEPENDENCIES["wabt.js"][1]))
    p.add_argument("--wabt-copyright",type=Path,default=Path(DEPENDENCIES["WABT-COPYRIGHT.txt"][1]))
    p.add_argument("--wabt-license",type=Path,default=Path(DEPENDENCIES["WABT-LICENSE.txt"][1]))
    a=p.parse_args()
    data=a.compiler.read_bytes()
    if len(data)!=394721 or hashlib.sha256(data).hexdigest()!=HASH:
        p.error("compiler does not match verified R51a artifact")
    deps={}
    for name,source in zip(DEPENDENCIES,(a.wabt,a.wabt_copyright,a.wabt_license)):
        try: content=source.read_bytes()
        except OSError as exc: p.error(str(exc))
        if hashlib.sha256(content).hexdigest()!=DEPENDENCIES[name][0]:
            p.error(f"{name} does not match pinned WABT dependency")
        deps[name]=content
    if a.zip and (a.zip.exists() or a.zip.resolve().is_relative_to(a.dist.resolve())):
        p.error("ZIP must be a new file outside the distribution directory")
    a.dist.mkdir(parents=True,exist_ok=False)
    for name,content in deps.items(): (a.dist/name).write_bytes(content)
    for name in SOURCES:
        shutil.copyfile(HERE/name,a.dist/name)
    (a.dist/"compiler.wasm").write_bytes(data)
    entries={f.name:hashlib.sha256(f.read_bytes()).hexdigest() for f in sorted(a.dist.iterdir()) if f.is_file()}
    (a.dist/"manifest.json").write_text(json.dumps(entries,indent=2,sort_keys=True)+"\n",encoding="utf-8")
    print(f"Packed {len(entries)} files: {a.dist}")
    if a.zip:
        with zipfile.ZipFile(a.zip,"x",compression=zipfile.ZIP_DEFLATED,compresslevel=9) as archive:
            for f in sorted(a.dist.iterdir()):
                info=zipfile.ZipInfo("NatkPlayground/"+f.name,date_time=(1980,1,1,0,0,0))
                info.compress_type=zipfile.ZIP_DEFLATED
                info.external_attr=0o100644<<16
                archive.writestr(info,f.read_bytes(),compresslevel=9)
        print(f"ZIP {a.zip}: {hashlib.sha256(a.zip.read_bytes()).hexdigest()}")
if __name__=="__main__": main()

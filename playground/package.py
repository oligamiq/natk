#!/usr/bin/env python3
"""Build the static playground from the explicitly supplied verified compiler."""
import argparse
import hashlib
import json
import re
import runpy
import subprocess
import shutil
import zipfile
from pathlib import Path

HERE=Path(__file__).resolve().parent
HASH="8034d4f37f2d674ffd5117f07300104ab6c9b9ce85bae9f56cafdc1149e3e322"
REVISION="597dffb8adeda9cadc18ef8b1731fe66855042f1"
SIZE=394721
DEPENDENCIES={
    "wabt.js":("7feaef035667f3d9aa7bc7c04af11e3421b9398e5c445b900c5227cba4bb4105", "/usr/lib/x86_64-linux-gnu/nodejs/wabt/index.js"),
    "WABT-COPYRIGHT.txt":("7267278f7f9999acf1344bc14260544471fafefc8bda2351815d7532942b063e","/usr/share/doc/wabt/copyright"),
    "WABT-LICENSE.txt":("cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30","/usr/share/common-licenses/Apache-2.0"),
}
SOURCES=("index.html","style.css","app.mjs","syntax.mjs","bundle.mjs","compile.mjs","host.mjs","wasm.mjs","runtime-diagnostics.mjs","compile-worker.mjs","run-worker.mjs","wat-worker.js","serve.py","README.md","_headers")
def digest(data):
    return hashlib.sha256(data).hexdigest()


def verified_identity(evidence, data):
    """Verify the CI-generated fixed-point evidence against this exact source.
    Evidence must be from our trusted build, not a downloaded arbitrary Wasm.
    CI runs actual native compiler stages and browser/host integration afterward.
    """
    root=HERE.parent
    git=lambda *args: subprocess.check_output(["git","-C",str(root),*args],text=True).strip()
    revision=git("rev-parse","HEAD")
    if not re.fullmatch(r"[0-9a-f]{40}",revision) or (evidence/"source-revision.txt").read_text().strip()!=revision:
        raise ValueError("compiler evidence revision does not match checkout")
    paths=["bootstrap","library","examples/codes/bootstrap-compile-bundle.nk","tools/bundle_bootstrap.py"]
    subprocess.run(["git","-C",str(root),"diff","--quiet","HEAD","--",*paths],check=True)
    if git("ls-files","--others","--exclude-standard","--","bootstrap"):
        raise ValueError("untracked bootstrap sources")
    bundler=runpy.run_path(str(root/"tools/bundle_bootstrap.py"))
    actual_bundle=b"".join(bundler["frame"](name,p.read_bytes()) for name,p in bundler["source_modules"]())
    if actual_bundle!=(evidence/"compiler.nkb").read_bytes():
        raise ValueError("compiler bundle does not match exact checkout sources")
    for n in (1,2,3):
        artifact=evidence/f"stage{n}.wasm"
        if artifact.read_bytes()!=data:
            raise ValueError(f"stage{n} compiler differs from supplied fixed point")
        subprocess.run(["wasm-tools","validate",str(artifact)],check=True)
    samples={}
    for name in ("arith","expect_warning"):
        artifact=evidence/"samples"/f"{name}.stage1.wasm"
        subprocess.run(["wasm-tools","validate",str(artifact)],check=True)
        samples[name]=digest(artifact.read_bytes())
    return {"revision":revision,"size":len(data),"sha256":digest(data),
            "source_bundle_sha256":digest(actual_bundle),"fixed_point_stages":[1,2,3],
            "native_sample_sha256":samples}


def generated_compile_module(identity):
    source=(HERE/"compile.mjs").read_text(encoding="utf-8")
    for name,value in (("COMPILER_SHA256",repr(identity["sha256"])),
                       ("COMPILER_SIZE",str(identity["size"])),
                       ("WEB_REPORTING_SUPPORTED","true"),
                       ("COMPILER_REVISION",repr(identity["revision"]))):
        source,count=re.subn(r"^export const "+name+r"=[^;\n]+;$",
                              "export const "+name+"="+value+";",source,flags=re.M)
        if count!=1: raise ValueError(f"missing unique compiler pin: {name}")
    return source


def generated_readme(identity):
    text=(HERE/"README.md").read_text(encoding="utf-8")
    marker="From an already packaged folder:"
    if text.count(marker)!=1: raise ValueError("missing README package instructions")
    return (f"# Natk Playground (verified CI compiler)\n"
            f"Actual Native compiler source revision: {identity['revision']}\n"
            f"Compiler bytes: {identity['size']}; SHA256: {identity['sha256']}\n"
            "Three native compiler generations matched; compiler and native sample identities are in compiler-proof.json.\n"
            "The browser verifies this exact artifact hash before compiling. Bounded Core execution with explicit reliable Web diagnostic callback or stack mode; "
            "no implicit general host access, WASI or stdout guarantee. Syntax highlighting remains presentation-only.\n\n"
            + marker + text.split(marker,1)[1])


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--compiler",required=True,type=Path)
    p.add_argument("--dist",required=True,type=Path)
    p.add_argument("--verified-evidence",type=Path,help="trusted CI fixed-point output directory for this exact checkout")
    p.add_argument("--zip",type=Path,help="optional deterministic portable ZIP outside dist")
    p.add_argument("--wabt",type=Path,default=Path(DEPENDENCIES["wabt.js"][1]))
    p.add_argument("--wabt-copyright",type=Path,default=Path(DEPENDENCIES["WABT-COPYRIGHT.txt"][1]))
    p.add_argument("--wabt-license",type=Path,default=Path(DEPENDENCIES["WABT-LICENSE.txt"][1]))
    a=p.parse_args()
    data=a.compiler.read_bytes()
    identity=None
    if a.verified_evidence:
        try: identity=verified_identity(a.verified_evidence,data)
        except (OSError,ValueError,subprocess.CalledProcessError) as exc: p.error(str(exc))
    elif len(data)!=SIZE or digest(data)!=HASH:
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
    if identity:
        (a.dist/"compile.mjs").write_text(generated_compile_module(identity),encoding="utf-8")
        (a.dist/"README.md").write_text(generated_readme(identity),encoding="utf-8")
        (a.dist/"compiler-proof.json").write_text(json.dumps(identity,indent=2,sort_keys=True)+"\n",encoding="utf-8")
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

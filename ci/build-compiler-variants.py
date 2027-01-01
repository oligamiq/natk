#!/usr/bin/env python3
"""Build and independently verify compiler variants from a trusted same-run seed.

This job is deliberately separate from the existing peripheral release
contract. No Rust rebuild, extra source checkout, or Pages deployment.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/"tools"))
from build_compiler_variant import build
from bundle_compiler_features import compose_revision
from compiler_features import resolve
from package_native_compiler_p2 import check_core, sections, COMPONENT_MAGIC

PROFILES={
    "full":("core-memoryless","wasi-p1","wasi-p2","wasi-p3"),
    "browser":("core-memoryless",),
    "p1":("core-memoryless","wasi-p1"),
    "p2":("core-memoryless","wasi-p2"),
    "p3":("core-memoryless","wasi-p3"),
}
REQUIRED_ACCEPTANCE={
    "corePureAndIoParity":True,
    "omittedTargetsRejectedWithoutPublication":True,
    "enabledTargetOutputParity":True,
    "enabledWasiExecuted":True,
}


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def validate_core(path: Path) -> None:
    subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(path)],check=True)
    check_core(path.read_bytes())


def verify_seed(seed: Path, revision: str) -> dict:
    if (seed/"source-revision.txt").read_text().strip()!=revision:
        raise ValueError("compiler seed source revision mismatch")
    source, manifest=compose_revision(revision,resolve(),root=ROOT)
    if (seed/"compiler.nkb").read_bytes()!=source:
        raise ValueError("compiler seed bundle does not match pinned source")
    raw=(seed/"stage3.wasm").read_bytes()
    for stage in (1,2,3):
        path=seed/f"stage{stage}.wasm"
        if path.read_bytes()!=raw:
            raise ValueError(f"full seed fixed point differs at stage {stage}")
        validate_core(path)
    command=seed/"stage2-command.wasm"
    package=command.read_bytes()
    if package[:8]!=COMPONENT_MAGIC:
        raise ValueError("seed compiler command is not a Wasm component")
    modules=[payload for tag,_,payload in sections(package) if tag==1]
    if len(modules)!=4 or modules[2]!=raw:
        raise ValueError("seed command nested compiler does not equal full fixed-point artifact")
    subprocess.run(["wasm-tools","validate",str(command)],check=True)
    return {"source_bundle_sha256":sha(source),"source_manifest":manifest,
            "compiler_command_sha256":sha(package),"full_sha256":sha(raw),"full_bytes":len(raw)}


def verify_acceptance(report: dict, paths: dict[str,Path]) -> dict:
    entries=report.get("compilerArtifacts")
    if not isinstance(entries,list) or len(entries)!=len(PROFILES):
        raise ValueError("compiler acceptance artifact set is incomplete")
    for (label,targets),entry in zip(PROFILES.items(),entries,strict=True):
        data=paths[label].read_bytes()
        if (entry.get("targets")!=list(targets) or entry.get("bytes")!=len(data)
                or entry.get("sha256")!=sha(data)
                or Path(entry.get("path","")).resolve()!=paths[label].resolve()):
            raise ValueError(f"compiler acceptance artifact identity mismatch: {label}")
    if any(report.get(key) is not value for key,value in REQUIRED_ACCEPTANCE.items()):
        raise ValueError("compiler runtime acceptance did not pass")
    if report.get("safetyNegativeFixtures")!=["type","cross-region","required-optimization"]:
        raise ValueError("compiler safety acceptance is incomplete")
    return {**REQUIRED_ACCEPTANCE,"safetyNegativeFixtures":report["safetyNegativeFixtures"]}


def write_json(path: Path, data: dict) -> None:
    with path.open("x",encoding="utf-8",newline="\n") as fp:
        json.dump(data,fp,sort_keys=True,indent=2)
        fp.write("\n")


def verify_profile_manifest(path: Path, artifact: Path, source_manifest: dict,
                            revision: str, seed_identity: dict) -> dict:
    data=json.loads(path.read_text(encoding="utf-8"))
    raw=artifact.read_bytes()
    expected={
        "source_revision":revision,
        "source_bundle_sha256":source_manifest["bundle_sha256"],
        "source_bundle_bytes":source_manifest["bundle_bytes"],
        "source_composition":source_manifest,
        "compiler_command_sha256":seed_identity["compiler_command_sha256"],
        "artifact_sha256":sha(raw),"artifact_bytes":len(raw),
    }
    if any(data.get(key)!=val for key,val in expected.items()):
        raise ValueError(f"compiler build manifest identity mismatch: {artifact.name}")
    validate_core(artifact)
    return {"artifact":artifact.name,"artifact_bytes":len(raw),"artifact_sha256":sha(raw),
            "targets":source_manifest["configured_targets"],
            "source_bundle_sha256":source_manifest["bundle_sha256"],
            "build_manifest":path.name,"build_manifest_sha256":sha(path.read_bytes())}


def run(seed: Path, revision: str, output: Path) -> None:
    seed=seed.resolve(strict=True)
    identity=verify_seed(seed,revision)
    output.mkdir()
    output=output.resolve(strict=True)
    paths={label:output/(label+".wasm") for label in PROFILES}
    compiler_command=seed/"stage2-command.wasm"
    shutil.copyfile(seed/"stage3.wasm",paths["full"])
    full_source=identity["source_manifest"]
    write_json(output/"full.json",{
        "schema":1,"kind":"verified-seed-compiler-artifact","source_revision":revision,
        "source_bundle_sha256":full_source["bundle_sha256"],
        "source_bundle_bytes":full_source["bundle_bytes"],
        "source_composition":full_source,
        "compiler_command_sha256":identity["compiler_command_sha256"],
        "artifact_sha256":identity["full_sha256"],"artifact_bytes":identity["full_bytes"],
        "fixed_point_stages":[1,2,3],
    })
    profiles={"full":verify_profile_manifest(output/"full.json",paths["full"],full_source,revision,identity)}
    profiles["full"]["fixed_point_stages"]=[1,2,3]
    for label in ("browser","p1","p2","p3"):
        selected=resolve("browser",enable=[] if label=="browser" else ["wasi-"+label])
        manifest=output/(label+".json")
        build(command=compiler_command,expected_sha256=identity["compiler_command_sha256"],
              revision=revision,selected=selected,output=paths[label],manifest=manifest,source_tree=ROOT)
        _,source_manifest=compose_revision(revision,selected,root=ROOT)
        profiles[label]=verify_profile_manifest(manifest,paths[label],source_manifest,revision,identity)
        print(f"{label}: {profiles[label]['artifact_bytes']} compiler Wasm bytes",flush=True)

    # Reproduce the browser artifact using its own restricted compiler source;
    # scratch packaging and stage2 bytes are removed immediately.
    source,source_manifest=compose_revision(revision,resolve("browser"),root=ROOT)
    if source_manifest["bundle_sha256"]!=profiles["browser"]["source_bundle_sha256"]:
        raise ValueError("browser fixed-point source differs from compiled source")
    with tempfile.TemporaryDirectory(prefix=".natk-variant-fixed.",dir=output.parent) as directory:
        scratch=Path(directory)
        command=scratch/"browser-command.wasm"
        result=scratch/"browser-stage2.wasm"
        subprocess.run([sys.executable,"-B",str(ROOT/"tools/package_native_compiler_p2.py"),
                        str(paths["browser"]),str(command),"--input-bytes","4194304",
                        "--arena-words","8388608","--block-slots","65536"],check=True)
        with result.open("xb") as file:
            subprocess.run(["wasmtime","run",str(command)],input=source,stdout=file,check=True,timeout=300)
        validate_core(result)
        if result.read_bytes()!=paths["browser"].read_bytes():
            raise ValueError("browser compiler self-reproduction differs")
    profiles["browser"]["fixed_point_stages"]=[1,2]

    acceptance=subprocess.check_output(
        ["node",str(ROOT/"tools/test_compiler_feature_artifacts.mjs"),str(paths["full"]),
         str(paths["browser"]),"--p1",str(paths["p1"]),"--p2",str(paths["p2"]),
         "--p3",str(paths["p3"])],timeout=120)
    actual=verify_acceptance(json.loads(acceptance),paths)
    write_json(output/"compiler-proof.json",{
        "schema":1,"kind":"verified-compiler-build-compositions","source_revision":revision,
        "compiler_command_sha256":identity["compiler_command_sha256"],
        "full_source_bundle_sha256":identity["source_bundle_sha256"],
        "profiles":profiles,"acceptance":actual,
    })
    files=sorted(path for path in output.iterdir() if path.is_file())
    with (output/"SHA256SUMS").open("x",encoding="ascii",newline="\n") as fp:
        for path in files:
            fp.write(f"{sha(path.read_bytes())}  {path.name}\n")
    print(f"Verified five compiler compositions including browser fixed point: {revision}")


def main() -> None:
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seed",type=Path,required=True)
    parser.add_argument("--revision",required=True)
    parser.add_argument("--output",type=Path,required=True)
    args=parser.parse_args()
    try:
        run(args.seed,args.revision,args.output)
    except (ValueError,OSError,subprocess.SubprocessError) as exc:
        parser.error(str(exc))


if __name__=="__main__":
    main()

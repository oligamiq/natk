"""Build a real native compiler Wasm using a pinned, trusted compiler command.

This is the bounded stage-0 build bridge, not the application build profile and
not general language-level cfg. The caller supplies an actual existing
verified full compiler command and its SHA256. Existing outputs are never
overwritten. The manifest records actual measured bytes and validator success;
runtime capability acceptance is a separate explicit artifact test.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from bundle_compiler_features import ROOT, compose_revision
from compiler_features import Composition, FeatureError, PROFILES, resolve
from package_native_compiler_p2 import check_core


def _sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _check_run(process: subprocess.CompletedProcess, purpose: str) -> None:
    if process.returncode:
        stderr = process.stderr or b""
        raise FeatureError(f"{purpose} failed ({process.returncode}): "
                           +stderr[-4096:].decode("utf-8",errors="replace").strip())


def _new_path(path: Path) -> Path:
    if not path.name or os.path.lexists(path):
        raise FeatureError(f"output must name a new file: {path}")
    if not path.parent.is_dir():
        raise FeatureError(f"output parent must exist: {path.parent}")
    return path.parent.resolve(strict=True)/path.name


def build(*, command: Path, expected_sha256: str, revision: str,
          selected: Composition, output: Path, manifest: Path,
          timeout: int = 300, source_tree: Path = ROOT) -> dict:
    if len(expected_sha256)!=64 or any(c not in "0123456789abcdef" for c in expected_sha256):
        raise FeatureError("compiler command SHA256 must be 64 lowercase hex digits")
    if not 1 <= timeout <= 3600:
        raise FeatureError("timeout must be 1 to 3600 seconds")
    output, manifest = _new_path(output), _new_path(manifest)
    if output==manifest or output.parent!=manifest.parent:
        raise FeatureError("artifact and manifest must be distinct new files in the same directory")
    trusted = command.read_bytes()
    if _sha(trusted)!=expected_sha256:
        raise FeatureError("compiler command SHA256 mismatch")
    source, source_manifest = compose_revision(revision,selected,root=source_tree)
    with tempfile.TemporaryDirectory(prefix=".natk-compiler-variant.",dir=output.parent) as temporary:
        work = Path(temporary)
        local_command = work/"compiler-command.wasm"
        local_command.write_bytes(trusted)  # execute exactly the hashed bytes
        candidate = work/"artifact.wasm"
        with candidate.open("xb") as file:
            result = subprocess.run(["wasmtime","run",str(local_command)],
                                    input=source,stdout=file,stderr=subprocess.PIPE,timeout=timeout)
        _check_run(result,"compiler execution")
        data = candidate.read_bytes()
        if not data.startswith(b"\x00asm\x01\x00\x00\x00"):
            raise FeatureError("compiler did not produce a core WebAssembly module")
        result = subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(candidate)],
                                stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=timeout)
        _check_run(result,"strict artifact validation")
        try:
            check_core(data)
        except (ValueError,IndexError,UnicodeError) as exc:
            raise FeatureError(f"native compiler backing ABI failed: {exc}") from exc
        artifact_manifest = {
            "schema":1,
            "kind":"built-compiler-artifact",
            "source_revision":revision,
            "source_bundle_sha256":_sha(source),
            "source_bundle_bytes":len(source),
            "source_composition":source_manifest,
            "compiler_command_sha256":expected_sha256,
            "artifact_sha256":_sha(data),
            "artifact_bytes":len(data),
            "validated_with":["wasm-tools validate --features=wasm1,multi-value","strict memoryless compiler backing ABI"],
            "runtime_acceptance":"not-run",
            "fixed_point":"not-run",
        }
        metadata = work/"artifact.json"
        metadata.write_text(json.dumps(artifact_manifest,sort_keys=True,indent=2)+"\n",
                            encoding="utf-8")
        # Same-filesystem hardlinks publish complete files without overwriting.
        # The artifact becomes visible last. If publication of it fails, roll
        # back only the metadata link that belongs to our staging file.
        os.link(metadata,manifest,follow_symlinks=False)
        try:
            os.link(candidate,output,follow_symlinks=False)
        except BaseException:
            try:
                if os.path.samestat(metadata.stat(),manifest.stat()):
                    manifest.unlink()
            except FileNotFoundError:
                pass
            raise
    return artifact_manifest


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler-command",type=Path,required=True)
    parser.add_argument("--compiler-command-sha256",required=True)
    parser.add_argument("--source-revision",required=True,help="exact Git commit; no checkout")
    parser.add_argument("--source-tree",type=Path,default=ROOT,help="explicit checkout root (default: helper repository)")
    parser.add_argument("--compiler-profile",choices=tuple(PROFILES),default="full")
    parser.add_argument("--feature",action="append",default=[])
    parser.add_argument("--no-feature",action="append",default=[])
    parser.add_argument("--output",type=Path,required=True)
    parser.add_argument("--manifest",type=Path,required=True)
    parser.add_argument("--timeout",type=int,default=300)
    args = parser.parse_args()
    try:
        selected = resolve(args.compiler_profile,enable=args.feature,disable=args.no_feature)
        result = build(command=args.compiler_command,expected_sha256=args.compiler_command_sha256,
                       revision=args.source_revision,selected=selected,output=args.output,
                       manifest=args.manifest,timeout=args.timeout,source_tree=args.source_tree)
    except (FeatureError,OSError,subprocess.TimeoutExpired,UnicodeError) as exc:
        parser.error(str(exc))
    print(f"built compiler {result['artifact_bytes']} bytes, sha256={result['artifact_sha256']}")


if __name__=="__main__":
    main()

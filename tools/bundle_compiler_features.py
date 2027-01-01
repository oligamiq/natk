"""Compose a compiler-source request (NOT a compiled compiler artifact).

Full is the original default compilation capability. Browser omits WASI
lowering only; native Core async, Flavor and safety machinery remain enabled.
This stage-0 tooling is not a replacement for native language-level cfg.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
from pathlib import Path
from compiler_features import Composition, FeatureError, PROFILES, resolve, render_module
from bundle_bootstrap import ROOT, source_modules, frame
from compiler_feature_overlay import validate_revision, overlay_module, REVIEWED_SOURCE_SHA256

OPTIONAL_MODULES = {
    "bootstrap::wasi_adapter_p1": "wasi-p1",
    "bootstrap::wasi_adapter_component": "component-adapter",
    "bootstrap::wasi_adapter_support": "wasi-adapter-support",
}


def compose(modules: list[tuple[str, Path]], selected: Composition) -> tuple[bytes, dict]:
    return compose_bytes([(name,path.read_bytes()) for name,path in modules], selected)


def _git(root: Path, *args: str) -> bytes:
    try:
        return subprocess.run(["git",*args],cwd=root,check=True,capture_output=True).stdout
    except subprocess.CalledProcessError as exc:
        raise FeatureError("cannot read pinned compiler source revision") from exc


def compose_revision(revision: str, selected: Composition, *, root: Path = ROOT) -> tuple[bytes, dict]:
    """Read exact tracked blobs without a new checkout or mutable worktree."""
    if len(revision)!=40 or any(c not in "0123456789abcdef" for c in revision):
        raise FeatureError("source revision must be the exact lowercase 40-digit git commit id")
    root = root.resolve(strict=True)
    actual = Path(_git(root,"rev-parse","--show-toplevel").decode().strip()).resolve(strict=True)
    if actual != root:
        raise FeatureError("source tree must be the exact Git checkout root")
    if _git(root,"cat-file","-t",revision).strip()!=b"commit":
        raise FeatureError("source revision does not identify a commit")
    paths = _git(root,"ls-tree","-r","--name-only","-z",revision,"--","bootstrap").split(b"\0")
    names = [(f"bootstrap::{Path(path.decode()).stem}",path.decode())
             for path in paths if path.startswith(b"bootstrap/") and path.count(b"/")==1
             and path.endswith(b".nk")]
    names += [("alloc::diagnostics","library/alloc/diagnostics.nk"),
              ("alloc::publish","library/alloc/publish.nk"),
              ("alloc::words","library/alloc/words.nk"),
              ("std::io::input","library/std/io/input.nk")]
    names.insert(0,("", "examples/codes/bootstrap-compile-bundle.nk"))
    return compose_bytes([(name,_git(root,"show",revision+":"+path)) for name,path in names],
                         selected, revision=revision)


def compose_bytes(modules: list[tuple[str, bytes]], selected: Composition, *,
                  revision: str | None = None) -> tuple[bytes, dict]:
    names = [name for name, _ in modules]
    if names.count("") != 1 or len(names) != len(set(names)):
        raise FeatureError("compiler root and module names must be unique")
    raw = dict(modules)
    restricted = len(selected.targets) != 4
    if restricted:
        validate_revision(raw)
    result = []
    omitted = []
    for name, path in [next(pair for pair in modules if pair[0] == ""), *sorted(pair for pair in modules if pair[0])]:
        feature = OPTIONAL_MODULES.get(name)
        if feature is not None and feature not in selected.features:
            omitted.append(name)
            continue
        data = render_module(overlay_module(name, raw[name], selected), selected)
        result.append((name, data))
    bundle = b"".join(frame(name, data) for name, data in result)
    manifest = {
        "schema": 1,
        "kind": "compiler-source-composition",
        "source_revision": revision,
        "selected_features": list(selected.features),
        "configured_targets": list(selected.targets),
        "omitted_modules": omitted,
        "stage0_overlay": "reviewed-E3a" if restricted else None,
        "reviewed_source_sha256": REVIEWED_SOURCE_SHA256 if restricted else {},
        "input_source_sha256": {name: hashlib.sha256(data).hexdigest()
                                 for name, data in sorted(raw.items())},
        "sources": [
            {"module": name, "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
            for name, data in result
        ],
        "bundle_bytes": len(bundle),
        "bundle_sha256": hashlib.sha256(bundle).hexdigest(),
    }
    return bundle, manifest


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--compiler-profile", default="full", choices=tuple(PROFILES))
    parser.add_argument("--source-revision", help="exact tracked Git commit (no checkout)")
    parser.add_argument("--feature", action="append", default=[])
    parser.add_argument("--no-feature", action="append", default=[])
    args = parser.parse_args()
    if args.output == args.manifest or args.output.exists() or args.manifest.exists() or args.output.is_symlink() or args.manifest.is_symlink():
        parser.error("outputs must be distinct new files")
    try:
        selected = resolve(args.compiler_profile, enable=args.feature, disable=args.no_feature)
        data, manifest = (compose_revision(args.source_revision, selected) if args.source_revision
                          else compose(source_modules(), selected))
        with args.output.open("xb") as out:
            out.write(data)
        try:
            with args.manifest.open("x", encoding="utf-8") as out:
                json.dump(manifest, out, ensure_ascii=False, sort_keys=True, indent=2)
                out.write("\n")
        except Exception:
            args.output.unlink()
            raise
    except (FeatureError, OSError, UnicodeError) as exc:
        parser.error(str(exc))
    print(f"{len(data)} compiler source bundle bytes; sha256={manifest['bundle_sha256']}")


if __name__ == "__main__":
    main()

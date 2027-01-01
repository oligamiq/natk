#!/usr/bin/env python3
"""Fail-closed verification/extraction of the exact static Natk Tutorial ZIP."""
import argparse
import hashlib
import html
import io
import json
from pathlib import Path, PurePosixPath
import re
import stat
import zipfile

MAX_ARCHIVE = 128 * 1024 * 1024
MAX_TOTAL = 128 * 1024 * 1024
MAX_FILE = 25 * 1024 * 1024
MAX_FILES = 20_000
SHA = re.compile(r"[0-9a-f]{64}")
REV = re.compile(r"[0-9a-f]{40}")
REQUIRED = {"index.html", "CI-SNAPSHOT.txt"}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, f"duplicate JSON key: {key}")
        result[key] = value
    return result


def safe_static_path(name):
    # Use POSIX paths only; no aliases or Windows separator/drive syntax.
    require(isinstance(name, str) and name and name.isascii(),
            "non-ASCII or empty archive path")
    require(not name.startswith("/") and "\\" not in name and ":" not in name
            and all(32 < ord(c) < 127 for c in name),
            f"unsafe archive path: {name!r}")
    parts = name.split("/")
    require(all(p not in {"", ".", ".."} for p in parts),
            f"unsafe archive path: {name!r}")
    require(str(PurePosixPath(name)) == name, f"aliased path: {name!r}")
    # Wrangler can infer Pages Functions or special routing files. This
    # deployment accepts only generated static book files, never those inputs.
    require(not any(part.lower() in {"functions", "_worker.js", "_worker.bundle",
                                    "_routes.json", "_headers", "_redirects",
                                    "wrangler.toml", "wrangler.json", "wrangler.jsonc"}
                    for part in parts),
            f"non-static deployment control file: {name!r}")
    require(all(not p.startswith(".") for p in parts) or name == ".nojekyll",
            f"unexpected hidden file: {name!r}")


def verify_runner(data, revision):
    base = "natk-runner/"
    prefix = base + revision + "/"
    expected = {"compile.mjs", "compile-worker.mjs", "run-worker.mjs", "bundle.mjs",
                "host.mjs", "wasm.mjs", "compiler.wasm", "compiler-proof.json"}
    all_names = {p for p in data if p.startswith(base)}
    names = {p[len(prefix):] for p in all_names if p.startswith(prefix)}
    marked = any(b'data-natk-run=' in body for p, body in data.items() if p.endswith('.html'))
    if not all_names and not marked:
        return  # historical books without executable examples
    require(marked and len(all_names) == len(names) and expected | {"examples.json"} <= names,
            "incomplete or unexpected book runner engine")
    proof = json.loads(data[prefix+"compiler-proof.json"], object_pairs_hook=unique_object)
    meta = json.loads(data[prefix+"examples.json"], object_pairs_hook=unique_object)
    require(isinstance(proof, dict) and isinstance(meta, dict), "invalid runner proof or metadata")
    web = meta.get("web_reporting", False)
    require(type(web) is bool, "invalid runner Web reporting metadata")
    if web:
        expected.add("runtime-diagnostics.mjs")
        require(data[prefix+"compile.mjs"].count(b"export const WEB_REPORTING_SUPPORTED=true;") == 1,
                "verified runner Web reporting capability pin missing")
    else:
        require(b"export const WEB_REPORTING_SUPPORTED=true;" not in data[prefix+"compile.mjs"],
                "unexpected runner Web reporting capability")
    require(names == expected | {"examples.json"}, "incomplete or unexpected book runner engine")
    compiler = data[prefix+"compiler.wasm"]
    digest = hashlib.sha256(compiler).hexdigest()
    require(proof.get("revision") == revision and meta.get("revision") == revision
            and proof.get("fixed_point_stages") == [1, 2, 3]
            and proof.get("size") == len(compiler) and proof.get("sha256") == digest
            and compiler.startswith(b"\0asm\x01\0\0\0")
            and SHA.fullmatch(proof.get("source_bundle_sha256", "")), "book runner compiler proof mismatch")
    require(meta.get("compiler") == {"size": len(compiler), "sha256": digest}
            and meta.get("assets_sha256") == {p: hashlib.sha256(data[prefix+p]).hexdigest() for p in expected}, "book runner asset identity mismatch")
    for name, value in (("COMPILER_REVISION", repr(revision)), ("COMPILER_SHA256", repr(digest)), ("COMPILER_SIZE", str(len(compiler)))):
        require(data[prefix+"compile.mjs"].count(f"export const {name}={value};".encode()) == 1, "book runner generated compiler pin mismatch")
    require(isinstance(meta.get("examples"), dict) and bool(meta["examples"]), "missing runnable example metadata")
    examples = meta["examples"]
    for name, row in examples.items():
        require(re.fullmatch(r"[A-Za-z0-9_-]+", name) and isinstance(row, dict)
                and SHA.fullmatch(row.get("source_sha256", ""))
                and isinstance(row.get("expected"), str) and row.get("mode", "run") in ("run", "check", "runtime-diagnostic")
                and (row["expected"] in (("overflow", "bounds") if web else ("unreachable",)) if row.get("mode") == "runtime-diagnostic" else row["expected"].isdecimal())
                and (row.get("reporting") in ("callback", "stack", "ordinary") if web else "reporting" not in row)
                and isinstance(row.get("modules"), list), "invalid runnable example metadata")
        seen_modules = set()
        for module in row["modules"]:
            require(isinstance(module, dict) and isinstance(module.get("path"), str)
                    and re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*", module["path"])
                    and module["path"] not in seen_modules and isinstance(module.get("source"), str)
                    and hashlib.sha256(module["source"].encode()).hexdigest() == module.get("sha256"), "runnable linked-module digest mismatch")
            seen_modules.add(module["path"])
    pattern = re.compile(rb'<pre><code class="language-nk" data-natk-run="([A-Za-z0-9_-]+)" data-natk-revision="([0-9a-f]{40})" data-natk-sha256="([0-9a-f]{64})"(?: data-natk-mode="(run|check|runtime-diagnostic)")?(?: data-natk-reporting="(callback|stack|ordinary)")?>(.*?)</code></pre>', re.S)
    seen = set()
    for path, body in data.items():
        if not path.endswith(".html"):
            continue
        matches = list(pattern.finditer(body))
        require(len(matches) == body.count(b'data-natk-run='), "invalid marked runnable block")
        for match in matches:
            name, rev, source_digest, mode, reporting, shown = match.groups()
            name = name.decode(); source_digest = source_digest.decode()
            require(name in examples and rev.decode() == revision
                    and examples[name]["source_sha256"] == source_digest
                    and examples[name].get("mode", "run") == (mode.decode() if mode else "run")
                    and examples[name].get("reporting") == (reporting.decode() if reporting else None)
                    and hashlib.sha256(html.unescape(shown.decode()).encode()).hexdigest() == source_digest,
                    "rendered runnable source identity mismatch")
            seen.add(name)
    require(seen == set(examples), "runnable metadata and code blocks differ")


def verify_archive(archive, checksum, revision):
    require(REV.fullmatch(revision), "revision must be a full lowercase commit SHA")
    expected_name = f"natk-tutorial-{revision}.zip"
    require(archive.name == expected_name and checksum.name == expected_name + ".sha256",
            "unexpected archive/checksum filename")
    require(archive.is_file() and not archive.is_symlink()
            and checksum.is_file() and not checksum.is_symlink(),
            "regular archive and checksum required")
    require(archive.stat().st_size <= MAX_ARCHIVE and checksum.stat().st_size <= 256,
            "oversized archive/checksum")
    raw = archive.read_bytes()
    expected = f"{hashlib.sha256(raw).hexdigest()}  {expected_name}\n".encode("ascii")
    require(checksum.read_bytes() == expected, "ZIP SHA-256 sidecar mismatch")
    with zipfile.ZipFile(io.BytesIO(raw)) as z:
        entries = z.infolist()
        names = [entry.filename for entry in entries]
        require(0 < len(entries) <= MAX_FILES and len(set(names)) == len(names),
                "empty, oversized or duplicate ZIP entries")
        require(sum(entry.file_size for entry in entries) <= MAX_TOTAL,
                "ZIP uncompressed total exceeds limit")
        require("BUILD.json" in names and REQUIRED.issubset(names),
                "missing build manifest or required tutorial files")
        for entry in entries:
            require(entry.orig_filename == entry.filename,
                    "NUL-truncated archive path")
            safe_static_path(entry.filename)
            require(not entry.is_dir() and entry.create_system == 3
                    and stat.S_IFMT(entry.external_attr >> 16) == stat.S_IFREG,
                    f"nonregular archive entry: {entry.filename!r}")
            require(not entry.flag_bits & 1 and entry.file_size <= MAX_FILE,
                    f"encrypted or oversized archive entry: {entry.filename!r}")
        # No directory/file conflicts, even if every individual name is safe.
        name_set = set(names)
        for name in names:
            parts = name.split("/")
            require(not any("/".join(parts[:i]) in name_set for i in range(1, len(parts))),
                    f"file/directory collision: {name!r}")
        data = {entry.filename: z.read(entry) for entry in entries}
    build = json.loads(data["BUILD.json"], object_pairs_hook=unique_object)
    require(isinstance(build, dict) and set(build) == {"source_revision", "kind", "target", "files_sha256"},
            "invalid BUILD.json fields")
    require((build["source_revision"], build["kind"], build["target"])
            == (revision, "tutorial-book", "html"), "artifact identity mismatch")
    manifest = build["files_sha256"]
    require(isinstance(manifest, dict)
            and set(manifest) == set(data) - {"BUILD.json"},
            "manifest entries do not exactly match ZIP")
    for path, digest in manifest.items():
        require(isinstance(digest, str) and SHA.fullmatch(digest)
                and hashlib.sha256(data[path]).hexdigest() == digest,
                f"manifest digest mismatch: {path!r}")
    snapshot = data["CI-SNAPSHOT.txt"].decode("utf-8").splitlines()
    require([line for line in snapshot if line.startswith("Compiler: ")] == [f"Compiler: {revision}"]
            and [line for line in snapshot if line.startswith("Book: ")] == [f"Book: {revision}"],
            "compiler/book snapshot revision mismatch")
    require(b"The Natk Tutorial Book" in data["index.html"], "unexpected book title")
    verify_runner(data, revision)
    return data


def extract_verified(archive, checksum, revision, output):
    require(not output.exists() and not output.is_symlink(), "output must be a new directory")
    require(output.parent.is_dir() and not output.parent.is_symlink(),
            "output parent must be an existing regular directory")
    data = verify_archive(archive, checksum, revision)
    # Write only after the entire archive, identity and every digest pass.
    output.mkdir()
    for name, body in data.items():
        out = output / name
        out.parent.mkdir(parents=True, exist_ok=True)
        with out.open("xb") as f:
            f.write(body)
    print(f"Verified and extracted {len(data)} static files for {revision}")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("archive", type=Path)
    p.add_argument("checksum", type=Path)
    p.add_argument("revision")
    p.add_argument("output", type=Path)
    args = p.parse_args()
    try:
        extract_verified(args.archive, args.checksum, args.revision, args.output)
    except (ValueError, OSError, zipfile.BadZipFile, UnicodeError) as e:
        p.exit(1, f"book verification failed: {e}\n")


if __name__ == "__main__":
    main()

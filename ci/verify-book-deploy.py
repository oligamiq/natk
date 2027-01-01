#!/usr/bin/env python3
"""Fail-closed verification/extraction of the exact static Natk Tutorial ZIP."""
import argparse
import hashlib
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

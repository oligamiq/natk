#!/usr/bin/env python3
"""Local-only regression cases for the tutorial deployment gate."""
import hashlib
import json
from pathlib import Path
import stat
import subprocess
import sys
import tempfile
import unittest
import warnings
import zipfile

GATE = Path(__file__).with_name("verify-book-deploy.py")
REV = "a" * 40
OTHER = "b" * 40
TITLE = b"<title>The Natk Tutorial Book</title>"


class VerifyBook(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.zip = self.root / f"natk-tutorial-{REV}.zip"
        self.sum = self.root / (self.zip.name + ".sha256")
        self.dest = self.root / "static"

    def fixture(self, *, files=None, revision=REV, kind="tutorial-book", target="html",
                manifest=None, extra=None, symlink=None, duplicate=None):
        if files is None:
            files = {
                "index.html": TITLE,
                "CI-SNAPSHOT.txt": f"Compiler: {REV}\nBook: {REV}\n".encode(),
                ".nojekyll": b"",
                "css/style.css": b"body{}",
            }
        hashes = {k: hashlib.sha256(v).hexdigest() for k, v in files.items()}
        build = {"source_revision": revision, "kind": kind, "target": target,
                 "files_sha256": hashes if manifest is None else manifest}
        def add(z, name, data, mode=stat.S_IFREG | 0o644):
            entry = zipfile.ZipInfo(name)
            entry.create_system = 3
            entry.external_attr = mode << 16
            z.writestr(entry, data)
        with zipfile.ZipFile(self.zip, "w") as z:
            for p, data in files.items():
                add(z, p, data, stat.S_IFLNK | 0o777 if p == symlink else stat.S_IFREG | 0o644)
            add(z, "BUILD.json", json.dumps(build).encode())
            if extra:
                add(z, extra, b"extra")
            if duplicate:
                with warnings.catch_warnings():
                    warnings.simplefilter("ignore", UserWarning)
                    add(z, duplicate, files[duplicate])
        self.sum.write_text(f"{hashlib.sha256(self.zip.read_bytes()).hexdigest()}  {self.zip.name}\n")

    def run_gate(self, expected_error=None):
        r = subprocess.run([sys.executable, str(GATE), str(self.zip), str(self.sum),
                            REV, str(self.dest)], capture_output=True, text=True)
        if expected_error:
            self.assertNotEqual(r.returncode, 0, r.stdout)
            self.assertIn(expected_error, r.stderr)
            self.assertFalse(self.dest.exists())
            self.assertFalse((self.root / "escape").exists())
        else:
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertEqual((self.dest / "index.html").read_bytes(), TITLE)
            self.assertEqual((self.dest / "css/style.css").read_bytes(), b"body{}")
            self.assertEqual((self.dest / ".nojekyll").read_bytes(), b"")

    def test_positive(self):
        self.fixture()
        self.run_gate()

    def test_checksum(self):
        self.fixture()
        self.sum.write_text(f"{'0'*64}  {self.zip.name}\n")
        self.run_gate("sidecar mismatch")

    def test_checksum_wrong_filename(self):
        self.fixture()
        self.sum.write_text(f"{hashlib.sha256(self.zip.read_bytes()).hexdigest()}  wrong.zip\n")
        self.run_gate("sidecar mismatch")

    def test_wrong_revision(self):
        self.fixture(revision=OTHER)
        self.run_gate("artifact identity mismatch")

    def test_wrong_kind(self):
        self.fixture(kind="native-tools")
        self.run_gate("artifact identity mismatch")

    def test_wrong_target(self):
        self.fixture(target="wasm")
        self.run_gate("artifact identity mismatch")

    def test_manifest_missing(self):
        self.fixture(manifest={})
        self.run_gate("manifest entries")

    def test_manifest_mismatch(self):
        files={"index.html": TITLE, "CI-SNAPSHOT.txt": f"Compiler: {REV}\nBook: {REV}\n".encode()}
        hashes={k: hashlib.sha256(v).hexdigest() for k,v in files.items()}
        hashes["index.html"]="0"*64
        self.fixture(files=files,manifest=hashes)
        self.run_gate("manifest digest mismatch")

    def test_extra(self):
        self.fixture(extra="extra.html")
        self.run_gate("manifest entries")

    def test_duplicate(self):
        self.fixture(duplicate="index.html")
        self.run_gate("duplicate ZIP entries")

    def test_traversal(self):
        self.fixture(extra="../escape")
        self.run_gate("unsafe archive path")

    def test_absolute(self):
        self.fixture(extra="/escape")
        self.run_gate("unsafe archive path")

    def test_backslash(self):
        self.fixture(extra="css\\escape")
        self.run_gate("unsafe archive path")

    def test_symlink(self):
        self.fixture(symlink="css/style.css")
        self.run_gate("nonregular archive entry")

    def test_function_file(self):
        self.fixture(extra="functions/index.js")
        self.run_gate("non-static deployment control file")

    def test_worker_file(self):
        self.fixture(extra="_worker.js")
        self.run_gate("non-static deployment control file")

    def test_snapshot_mismatch(self):
        self.fixture(files={"index.html":TITLE,
                            "CI-SNAPSHOT.txt": f"Compiler: {REV}\nBook: {OTHER}\n".encode()})
        self.run_gate("snapshot revision mismatch")

    def test_title_mismatch(self):
        self.fixture(files={"index.html": b"<title>Other site</title>",
                            "CI-SNAPSHOT.txt": f"Compiler: {REV}\nBook: {REV}\n".encode()})
        self.run_gate("unexpected book title")

    def test_refuse_existing_destination(self):
        self.fixture()
        self.dest.mkdir()
        marker=self.dest/"marker"
        marker.write_bytes(b"preserved")
        r=subprocess.run([sys.executable, str(GATE), str(self.zip), str(self.sum),
                          REV,str(self.dest)],capture_output=True,text=True)
        self.assertNotEqual(r.returncode,0)
        self.assertIn("new directory",r.stderr)
        self.assertEqual(marker.read_bytes(),b"preserved")


if __name__ == "__main__":
    unittest.main(verbosity=2)

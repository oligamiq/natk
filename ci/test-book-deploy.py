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

    def runner_fixture(self):
        source = b"fn main()->u64{return 42;}\n"
        source_hash = hashlib.sha256(source).hexdigest()
        block = f'<pre><code class="language-nk" data-natk-run="return" data-natk-revision="{REV}" data-natk-sha256="{source_hash}">'.encode() + source.replace(b">", b"&gt;") + b"</code></pre>"
        files = {"index.html": TITLE, "regions.html": block,
                 "CI-SNAPSHOT.txt": f"Compiler: {REV}\nBook: {REV}\n".encode(),
                 ".nojekyll": b"", "css/style.css": b"body{}"}
        prefix = "natk-runner/" + REV + "/"
        wasm = b"\0asm\x01\0\0\0"
        h = hashlib.sha256(wasm).hexdigest()
        proof = {"revision": REV, "size": len(wasm), "sha256": h,
                 "fixed_point_stages": [1, 2, 3], "source_bundle_sha256": "0"*64}
        assets = {p: b"// fixture" for p in ("compile-worker.mjs", "run-worker.mjs", "bundle.mjs", "host.mjs", "wasm.mjs")}
        assets.update({"compiler.wasm": wasm, "compiler-proof.json": json.dumps(proof).encode(),
                       "compile.mjs": f"export const COMPILER_REVISION={REV!r};\nexport const COMPILER_SHA256={h!r};\nexport const COMPILER_SIZE={len(wasm)};".encode()})
        meta = {"revision": REV, "compiler": {"size": len(wasm), "sha256": h},
                "assets_sha256": {p: hashlib.sha256(x).hexdigest() for p, x in assets.items()},
                "examples": {"return": {"expected": "42", "source_sha256": source_hash, "modules": []}}}
        files.update({prefix+p: x for p, x in assets.items()})
        files[prefix+"examples.json"] = json.dumps(meta).encode()
        return files

    def test_runner_valid(self):
        self.fixture(files=self.runner_fixture())
        self.run_gate()
        self.assertTrue((self.dest/"natk-runner"/REV/"compiler.wasm").is_file())

    def web_runner_fixture(self):
        files = self.runner_fixture()
        prefix = f"natk-runner/{REV}/"
        files[prefix+"runtime-diagnostics.mjs"] = b"// verified runtime fixture"
        files[prefix+"compile.mjs"] += b"\nexport const WEB_REPORTING_SUPPORTED=true;"
        meta = json.loads(files[prefix+"examples.json"])
        meta["web_reporting"] = True
        meta["examples"]["return"]["reporting"] = "callback"
        meta["assets_sha256"] = {name[len(prefix):]: hashlib.sha256(body).hexdigest()
                                 for name, body in files.items()
                                 if name.startswith(prefix) and not name.endswith("/examples.json")}
        files[prefix+"examples.json"] = json.dumps(meta).encode()
        files["regions.html"] = files["regions.html"].replace(b'">fn main', b'" data-natk-reporting="callback">fn main')
        return files

    def test_runner_web_reporting(self):
        self.fixture(files=self.web_runner_fixture()); self.run_gate()

    def test_runner_web_reporting_missing_helper(self):
        files = self.web_runner_fixture(); del files[f"natk-runner/{REV}/runtime-diagnostics.mjs"]
        self.fixture(files=files); self.run_gate("incomplete or unexpected book runner engine")

    def test_runner_web_reporting_wrong_pin(self):
        files = self.web_runner_fixture(); name = f"natk-runner/{REV}/compile.mjs"
        files[name] = files[name].replace(b"SUPPORTED=true", b"SUPPORTED=false")
        self.fixture(files=files); self.run_gate("verified runner Web reporting capability pin missing")

    def test_runner_web_reporting_unadvertised_capability(self):
        files = self.web_runner_fixture(); name = f"natk-runner/{REV}/examples.json"
        meta = json.loads(files[name]); meta["web_reporting"] = False
        files[name] = json.dumps(meta).encode()
        self.fixture(files=files); self.run_gate("unexpected runner Web reporting capability")

    def test_runner_web_reporting_tampered_helper(self):
        files = self.web_runner_fixture(); files[f"natk-runner/{REV}/runtime-diagnostics.mjs"] += b"// changed"
        self.fixture(files=files); self.run_gate("book runner asset identity mismatch")

    def test_runner_web_reporting_preset_mismatch(self):
        files = self.web_runner_fixture()
        files["regions.html"] = files["regions.html"].replace(b'data-natk-reporting="callback"', b'data-natk-reporting="ordinary"')
        self.fixture(files=files); self.run_gate("rendered runnable source identity mismatch")

    def test_runner_web_reporting_runtime_diagnostic(self):
        files = self.web_runner_fixture(); name = f"natk-runner/{REV}/examples.json"
        meta = json.loads(files[name]); meta["examples"]["return"].update(mode="runtime-diagnostic", expected="overflow")
        files[name] = json.dumps(meta).encode()
        files["regions.html"] = files["regions.html"].replace(b' data-natk-reporting=', b' data-natk-mode="runtime-diagnostic" data-natk-reporting=')
        self.fixture(files=files); self.run_gate()

    def test_runner_missing_engine(self):
        files = self.runner_fixture(); del files[f"natk-runner/{REV}/run-worker.mjs"]
        self.fixture(files=files); self.run_gate("incomplete or unexpected book runner engine")

    def test_runner_wrong_proof_revision(self):
        files = self.runner_fixture(); name = f"natk-runner/{REV}/compiler-proof.json"
        proof = json.loads(files[name]); proof["revision"] = OTHER; files[name] = json.dumps(proof).encode()
        self.fixture(files=files); self.run_gate("book runner compiler proof mismatch")

    def test_runner_tampered_engine(self):
        files = self.runner_fixture(); files[f"natk-runner/{REV}/host.mjs"] = b"different file"
        self.fixture(files=files); self.run_gate("book runner asset identity mismatch")

    def test_runner_wrong_generated_pin(self):
        files = self.runner_fixture(); name = f"natk-runner/{REV}/compile.mjs"
        files[name] = files[name].replace(REV.encode(), OTHER.encode())
        meta = json.loads(files[f"natk-runner/{REV}/examples.json"]); meta["assets_sha256"]["compile.mjs"] = hashlib.sha256(files[name]).hexdigest()
        files[f"natk-runner/{REV}/examples.json"] = json.dumps(meta).encode()
        self.fixture(files=files); self.run_gate("book runner generated compiler pin mismatch")

    def test_runner_rendered_source_mismatch(self):
        files = self.runner_fixture(); files["regions.html"] = files["regions.html"].replace(b"return 42", b"return 43")
        self.fixture(files=files); self.run_gate("rendered runnable source identity mismatch")

    def test_runner_rendered_revision_mismatch(self):
        files = self.runner_fixture(); files["regions.html"] = files["regions.html"].replace(REV.encode(), OTHER.encode())
        self.fixture(files=files); self.run_gate("rendered runnable source identity mismatch")

    def test_runner_check_mode(self):
        files = self.runner_fixture(); name = f"natk-runner/{REV}/examples.json"
        meta = json.loads(files[name]); meta["examples"]["return"].update(mode="check", expected="301")
        files[name] = json.dumps(meta).encode(); files["regions.html"] = files["regions.html"].replace(b'">fn main', b'" data-natk-mode="check">fn main')
        self.fixture(files=files); self.run_gate()

    def test_runner_mode_mismatch(self):
        files = self.runner_fixture(); name = f"natk-runner/{REV}/examples.json"
        meta = json.loads(files[name]); meta["examples"]["return"].update(mode="check", expected="301")
        files[name] = json.dumps(meta).encode()
        self.fixture(files=files); self.run_gate("rendered runnable source identity mismatch")

    def test_runner_runtime_diagnostic_mode(self):
        files = self.runner_fixture(); name = f"natk-runner/{REV}/examples.json"
        meta = json.loads(files[name]); meta["examples"]["return"].update(mode="runtime-diagnostic", expected="unreachable")
        files[name] = json.dumps(meta).encode(); files["regions.html"] = files["regions.html"].replace(b'">fn main', b'" data-natk-mode="runtime-diagnostic">fn main')
        self.fixture(files=files); self.run_gate()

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

"""Explicit source bundle profile transport and no-overwrite tests."""
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOL = Path(__file__).with_name("bundle_bootstrap.py")


class BundleProfileTests(unittest.TestCase):
    def test_marker_variants_preserve_exact_source(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "main.nk"
            body = b"fn main()->u64{return 42;}\r\n"
            source.write_bytes(body)
            for idx, (options, marker) in enumerate([
                ([], b""),
                (["--debug"], b"@core-debug"),
                (["--profile", "release"], b"@core-release"),
                (["--target", "wasi-p1", "--release"], b"@wasi-p1"),
                (["--target", "wasi-p3", "--debug"], b"@wasi-p3-debug"),
            ]):
                output = root / f"{idx}.nkb"
                cmd = [sys.executable, str(TOOL), str(output), "--source", str(source), *options]
                subprocess.run(cmd, check=True, capture_output=True)
                self.assertEqual(output.read_bytes(), marker + b"\n" + str(len(body)).encode() + b"\n" + body + b"\n@\n")
                self.assertNotEqual(subprocess.run(cmd, capture_output=True).returncode, 0)
                self.assertEqual(output.read_bytes().split(b"\n", 1)[0], marker)

    def test_conflicting_profile_and_bootstrap_metadata_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "main.nk"
            source.write_text("fn main()->u64{return 42;}")
            output = root / "new.nkb"
            for options in [
                ["--source", str(source), "--debug", "--release"],
                ["--profile", "debug"],
                ["--source", str(source), "--module", "a", str(source), "--module", "a", str(source)],
            ]:
                result = subprocess.run([sys.executable, str(TOOL), str(output), *options], capture_output=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()

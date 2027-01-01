"""Synthetic gate tests only; they do not claim compiler artifact verification."""
import hashlib
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/"tools"))
from package_native_compiler_p2 import leb, COMPONENT_MAGIC
spec=importlib.util.spec_from_file_location("compiler_variant_ci",ROOT/"ci/build-compiler-variants.py")
ci=importlib.util.module_from_spec(spec)
spec.loader.exec_module(ci)
REV="1"*40
RAW=b"fixture raw compiler"
BUNDLE=b"fixture compiler source"


def sha(data): return hashlib.sha256(data).hexdigest()


def command(raw):
    return COMPONENT_MAGIC+b"".join(b"\x01"+leb(len(v))+v for v in (b"a",b"b",raw,b"d"))


class SeedTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.seed=Path(self.temp.name)
        for n in (1,2,3): (self.seed/f"stage{n}.wasm").write_bytes(RAW)
        (self.seed/"stage2-command.wasm").write_bytes(command(RAW))
        (self.seed/"compiler.nkb").write_bytes(BUNDLE)
        (self.seed/"source-revision.txt").write_text(REV+"\n")
        for mock in (
            patch.object(ci,"compose_revision",return_value=(BUNDLE,{"schema":1})),
            patch.object(ci,"validate_core",return_value=None),
            patch.object(ci.subprocess,"run"),
        ):
            mock.start()
            self.addCleanup(mock.stop)

    def test_verified_seed_has_exact_nested_core(self):
        result=ci.verify_seed(self.seed,REV)
        self.assertEqual(result["compiler_command_sha256"],sha(command(RAW)))
        self.assertEqual(result["source_bundle_sha256"],sha(BUNDLE))

    def test_seed_commit_bundle_and_fixed_point_must_match(self):
        for path,invalid,message in [
            ("source-revision.txt",b"foreign\n","revision"),
            ("compiler.nkb",b"foreign","bundle"),
            ("stage2.wasm",b"foreign","fixed point"),
            ("stage2-command.wasm",command(b"foreign"),"nested"),
        ]:
            with self.subTest(path=path):
                file=self.seed/path
                original=file.read_bytes()
                file.write_bytes(invalid)
                with self.assertRaisesRegex(ValueError,message): ci.verify_seed(self.seed,REV)
                file.write_bytes(original)


class AcceptanceTests(unittest.TestCase):
    def test_verified_acceptance_binds_exact_artifact_identity(self):
        with tempfile.TemporaryDirectory() as temporary:
            root=Path(temporary)
            paths={}
            artifacts=[]
            for label,targets in ci.PROFILES.items():
                path=root/(label+".wasm")
                data=label.encode()
                path.write_bytes(data)
                paths[label]=path
                artifacts.append({"path":str(path),"targets":list(targets),
                                  "bytes":len(data),"sha256":sha(data)})
            report={"compilerArtifacts":artifacts,**ci.REQUIRED_ACCEPTANCE,
                    "safetyNegativeFixtures":["type","cross-region","required-optimization"]}
            result=ci.verify_acceptance(report,paths)
            self.assertTrue(result["enabledWasiExecuted"])
            self.assertNotIn("compilerArtifacts",result)
            bad=json.loads(json.dumps(report))
            bad["compilerArtifacts"][2]["sha256"]="0"*64
            with self.assertRaisesRegex(ValueError,"artifact identity"):
                ci.verify_acceptance(bad,paths)
            bad=json.loads(json.dumps(report))
            bad["omittedTargetsRejectedWithoutPublication"]=False
            with self.assertRaisesRegex(ValueError,"acceptance"):
                ci.verify_acceptance(bad,paths)


if __name__=="__main__": unittest.main()

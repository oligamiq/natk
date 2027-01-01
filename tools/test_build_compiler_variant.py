"""No compiled artifact substitution in production; mocked subprocess failure tests."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
from compiler_features import FeatureError, resolve
from build_compiler_variant import build
from package_native_compiler_p2 import ABI,leb

REV = "89ea1c0653f73d318ad58754727a9b6fd9ea19de"
COMPILER = b"reviewed compiler command"
def name(s):
    b=s.encode()
    return leb(len(b))+b
def section(tag,payload):
    return bytes([tag])+leb(len(payload))+payload
WASM = (b"\x00asm\x01\x00\x00\x00"
        +section(2,leb(len(ABI))+b"".join(name(m)+name(f)+b"\0\0" for m,f in sorted(ABI)))
        +section(7,leb(1)+name("_start")+b"\0\0"))
SHA = hashlib.sha256(COMPILER).hexdigest()


class BuildTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.directory = Path(self.temp.name)
        self.command = self.directory/"trusted.wasm"
        self.command.write_bytes(COMPILER)
        self.output = self.directory/"variant.wasm"
        self.manifest = self.directory/"variant.json"
        self.source_mock = patch("build_compiler_variant.compose_revision",
                                 return_value=(b"source",{"schema":1,"configured_targets":["core-memoryless"]}))
        self.source_mock.start()
        self.addCleanup(self.source_mock.stop)

    def invoke(self, **extra):
        arguments = dict(command=self.command, expected_sha256=SHA, revision=REV,
                         selected=resolve("browser"), output=self.output, manifest=self.manifest)
        arguments.update(extra)
        return build(**arguments)

    def test_hash_mismatch_and_existing_output(self):
        with self.assertRaises(FeatureError):
            self.invoke(expected_sha256="0"*64)
        self.assertFalse(self.output.exists())
        self.assertFalse(self.manifest.exists())
        self.output.write_bytes(b"existing")
        with self.assertRaises(FeatureError):
            self.invoke()
        self.assertEqual(self.output.read_bytes(),b"existing")
        self.assertFalse(self.manifest.exists())

    def test_compiler_failure_no_partial(self):
        def fail(args,**kwargs):
            kwargs["stdout"].write(b"partial")
            return subprocess.CompletedProcess(args,1,stderr=b"compile error")
        with patch("build_compiler_variant.subprocess.run",side_effect=fail), self.assertRaises(FeatureError):
            self.invoke()
        self.assertEqual(sorted(p.name for p in self.directory.iterdir()),["trusted.wasm"])

    def test_validator_failure_no_partial(self):
        def fail(args,**kwargs):
            if args[0]=="wasmtime":
                kwargs["stdout"].write(WASM)
                return subprocess.CompletedProcess(args,0,stderr=b"")
            return subprocess.CompletedProcess(args,1,stderr=b"verification failed")
        with patch("build_compiler_variant.subprocess.run",side_effect=fail),self.assertRaises(FeatureError):
            self.invoke()
        self.assertEqual(sorted(p.name for p in self.directory.iterdir()),["trusted.wasm"])

    def test_wrong_compiler_backing_abi_refused(self):
        def wrong(args,**kwargs):
            if args[0]=="wasmtime":
                kwargs["stdout"].write(b"\x00asm\x01\x00\x00\x00")
            return subprocess.CompletedProcess(args,0,stderr=b"")
        with patch("build_compiler_variant.subprocess.run",side_effect=wrong),self.assertRaises(FeatureError):
            self.invoke()
        self.assertEqual(sorted(p.name for p in self.directory.iterdir()),["trusted.wasm"])

    def test_publish_race_does_not_overwrite_or_leave_manifest(self):
        def ok(args,**kwargs):
            if args[0]=="wasmtime":
                kwargs["stdout"].write(WASM)
            return subprocess.CompletedProcess(args,0,stderr=b"")
        actual_link = os.link
        def race(source, destination, **kwargs):
            if destination == self.output:
                destination.write_bytes(b"racing producer")
                raise FileExistsError(destination)
            return actual_link(source,destination,**kwargs)
        with patch("build_compiler_variant.subprocess.run",side_effect=ok), \
             patch("build_compiler_variant.os.link",side_effect=race),self.assertRaises(FileExistsError):
            self.invoke()
        self.assertEqual(self.output.read_bytes(),b"racing producer")
        self.assertFalse(self.manifest.exists())
        self.assertEqual(sorted(p.name for p in self.directory.iterdir()),["trusted.wasm","variant.wasm"])

    def test_success_manifest_binds_measured_output(self):
        def ok(args,**kwargs):
            if args[0]=="wasmtime":
                self.assertEqual(Path(args[-1]).read_bytes(),COMPILER)
                self.assertEqual(kwargs["input"],b"source")
                kwargs["stdout"].write(WASM)
            return subprocess.CompletedProcess(args,0,stderr=b"")
        with patch("build_compiler_variant.subprocess.run",side_effect=ok):
            result=self.invoke()
        self.assertEqual(self.output.read_bytes(),WASM)
        self.assertEqual(json.loads(self.manifest.read_text()),result)
        self.assertEqual(result["artifact_sha256"],hashlib.sha256(WASM).hexdigest())
        self.assertEqual(result["compiler_command_sha256"],SHA)
        self.assertEqual(result["artifact_bytes"],len(WASM))
        self.assertEqual(result["runtime_acceptance"],"not-run")
        self.assertEqual(sorted(p.name for p in self.directory.iterdir()),
                         ["trusted.wasm","variant.json","variant.wasm"])


if __name__=="__main__":
    unittest.main()

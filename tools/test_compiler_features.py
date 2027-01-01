"""Compiler build composition tests (not user program target/profile tests)."""
import hashlib
from itertools import combinations
import subprocess
import tempfile
import unittest
from pathlib import Path
from bundle_compiler_features import compose, compose_revision
from bundle_bootstrap import ROOT, source_modules, frame
from compiler_feature_overlay import items, overlay_module, validate_revision, REVIEWED_SOURCE_SHA256
from compiler_features import resolve, render_module, FeatureError


class CompilerFeatureTests(unittest.TestCase):
    def test_default_is_full(self):
        self.assertEqual(resolve(), resolve("full"))
        self.assertEqual(resolve().targets, ("core-memoryless", "wasi-p1", "wasi-p2", "wasi-p3"))

    def test_browser_and_single_target(self):
        browser = resolve("browser")
        self.assertEqual(browser.targets, ("core-memoryless",))
        self.assertEqual(resolve("browser", enable=["wasi-p3"]).targets,
                         ("core-memoryless", "wasi-p3"))
        self.assertIn("wasi-adapter-support", resolve("browser", enable=["wasi-p3"]).features)
        self.assertIn("component-adapter", resolve("browser", enable=["wasi-p2"]).features)
        self.assertNotIn("component-adapter", browser.features)

    def test_invalid_requests(self):
        for args in [("nonsense", [], []), ("browser", ["unknown"], []),
                     ("full", [], ["core-memoryless"]), ("full", [], ["component-adapter"]),
                     ("browser", ["wasi-p2"], ["wasi-p2"])]:
            with self.subTest(args=args), self.assertRaises(FeatureError):
                resolve(args[0], enable=args[1], disable=args[2])

    def test_deterministic_resolution(self):
        self.assertEqual(resolve("browser", enable=["wasi-p2", "wasi-p1"]),
                         resolve("browser", enable=["wasi-p1", "wasi-p2", "wasi-p1"]))

    def test_item_cfg_excludes_only_selected_items(self):
        content = b'''// #[cfg(feature = "wasi-p1")]
#[cfg(feature = "wasi-p1")]
pub fn emit()->u64 { /* } */ return 1; }
#[cfg(not(feature = "wasi-p1"))]
pub fn emit()->u64 { return 108; }
#[copy]
pub struct S{pub x:u64}
fn main()->u64 { return emit(); }
'''
        full = render_module(content, resolve())
        browser = render_module(content, resolve("browser"))
        self.assertIn(b"return 1;", full)
        self.assertNotIn(b"return 108;", full)
        self.assertNotIn(b"return 1;", browser)
        self.assertIn(b"return 108;", browser)
        self.assertIn(b"#[copy]", browser)
        self.assertEqual(len(content), len(browser))
        self.assertEqual(content.count(b"\n"), browser.count(b"\n"))
        self.assertEqual(render_module(content, resolve("browser")), browser)

    def test_cfg_use_and_lexical_boundaries(self):
        content = b'''#[cfg(feature = "wasi-p2")] use bootstrap::adapter::run;
fn f()->u64 { /* #[cfg(feature = "wasi-p1")] */ return 2; }
'''
        self.assertNotIn(b"use bootstrap", render_module(content, resolve("browser")))
        self.assertIn(b"use bootstrap", render_module(content, resolve()))
        self.assertIn(b"#[cfg(feature", render_module(content, resolve()))

    def test_full_source_bytes_equal_legacy_before_annotations(self):
        modules = source_modules()
        if any(b"#[cfg(" in path.read_bytes() for _, path in modules):
            self.skipTest("native cfg markers have been integrated")
        legacy = b"".join(frame(name, path.read_bytes()) for name, path in modules)
        bundle, manifest = compose(modules, resolve())
        self.assertEqual(bundle, legacy)
        self.assertEqual(manifest["bundle_sha256"], hashlib.sha256(legacy).hexdigest())
        self.assertEqual(manifest["configured_targets"], list(resolve().targets))

    def test_restricted_unreviewed_build_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            p = Path(directory) / "root.nk"
            p.write_bytes(b"fn main()->u64{return 0;}")
            with self.assertRaises(FeatureError):
                compose([("", p)], resolve("browser"))
        sources = {name: path.read_bytes() for name,path in source_modules()}
        validate_revision(sources)
        sources["bootstrap::bundle_codegen"] += b"// changed"
        with self.assertRaisesRegex(FeatureError, "source changed"):
            validate_revision(sources)

    def test_deterministic_source_bundle_and_omitted_module(self):
        modules = source_modules()
        browser = resolve("browser")
        bundle, manifest = compose(modules, browser)
        self.assertEqual(compose(modules[::-1], browser), (bundle, manifest))
        self.assertEqual(manifest["omitted_modules"], ["bootstrap::wasi_adapter_component",
                         "bootstrap::wasi_adapter_p1", "bootstrap::wasi_adapter_support"])
        self.assertEqual(manifest["kind"], "compiler-source-composition")
        self.assertLess(len(bundle), compose(modules, resolve())[1]["bundle_bytes"])
        self.assertNotIn(b"p1_stdout_header", bundle)
        self.assertNotIn(b"p2_file_verify", bundle)
        self.assertNotIn(b"p3_file_verify", bundle)
        self.assertIn(b"if !compiler_target_enabled(target){return initial_bad(108);}", bundle)
        self.assertIn(b"if !compiler_target_enabled(target){return compiled(108,false);}", bundle)

    def test_individual_adapter_targets_are_independent(self):
        modules = source_modules()
        full_sources = dict(modules)
        for phase in (1,2,3):
            with self.subTest(phase=phase):
                name = f"wasi-p{phase}"
                selected = resolve("browser", enable=[name])
                bundle, manifest = compose(modules, selected)
                self.assertEqual(manifest["configured_targets"], ["core-memoryless",name])
                self.assertIn(f"p{phase}_file_verify".encode(), bundle)
                for omitted in {1,2,3}-{phase}:
                    self.assertNotIn(f"p{omitted}_file_verify".encode(), bundle)
                if phase == 1:
                    self.assertIn("bootstrap::wasi_adapter_component", manifest["omitted_modules"])
                else:
                    self.assertIn("bootstrap::wasi_adapter_p1", manifest["omitted_modules"])
                codegen = full_sources["bootstrap::bundle_codegen"].read_bytes()
                rendered = render_module(overlay_module("bootstrap::bundle_codegen",codegen,selected), selected)
                names = [d.name for d in items(rendered) if d.kind == b"fn"]
                self.assertEqual(len(names),len(set(names)))
                self.assertIn(f"compiler_wasi_p{phase}_enabled()->bool{{return true;}}".encode(),rendered)

    def test_all_wasi_target_subsets_are_deterministic(self):
        targets = ["wasi-p1","wasi-p2","wasi-p3"]
        modules = source_modules()
        for count in range(4):
            for enabled in combinations(targets,count):
                disabled = [t for t in targets if t not in enabled]
                with self.subTest(enabled=enabled):
                    a = resolve("browser",enable=enabled)
                    b = resolve("full",disable=disabled)
                    self.assertEqual(a,b)
                    self.assertEqual(a.targets,("core-memoryless",*enabled))
                    source,manifest = compose(modules,a)
                    self.assertEqual(manifest["configured_targets"],list(a.targets))
                    for target in targets:
                        symbol = (target[-2:]+"_file_verify").encode()
                        self.assertEqual(symbol in source,target in enabled)
    def test_pinned_commit_source_matches_reviewed_manifest(self):
        # A shallow CI checkout still has its own exact commit. The reviewed
        # module SHA checks independently reject any changed overlay source.
        revision = subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip()
        selected = resolve("browser")
        pinned_bundle, pinned_manifest = compose_revision(revision, selected)
        self.assertEqual(compose_revision(revision,selected),(pinned_bundle,pinned_manifest))
        for name,expected in pinned_manifest["reviewed_source_sha256"].items():
            path = "bootstrap/"+name.split("::")[-1]+".nk"
            source = subprocess.check_output(["git","show",revision+":"+path],cwd=ROOT)
            self.assertEqual(hashlib.sha256(source).hexdigest(),expected)
        self.assertEqual(pinned_manifest["source_revision"], revision)
        self.assertEqual(compose_revision(revision,selected,root=ROOT),(pinned_bundle,pinned_manifest))
        with self.assertRaisesRegex(FeatureError, "exact Git checkout root"):
            compose_revision(revision,selected,root=ROOT / "tools")
        with self.assertRaises(FeatureError):
            compose_revision("--help", resolve())

    def test_overlay_anchor_shape_refused(self):
        codegen = dict(source_modules())["bootstrap::bundle_codegen"].read_bytes()
        selected = resolve("browser",enable=["wasi-p3"])
        altered = codegen.replace(b"if target==2{",b"if target==3{")
        with self.assertRaises(FeatureError):
            overlay_module("bootstrap::bundle_codegen",altered,selected)

    def test_fail_closed(self):
        for content in [b'#[cfg(feature = "typo")] fn f()->u64{return 0;}',
                        b'#[cfg(feature = "wasi-p1")] fn f()->u64{',
                        b'fn f()->u64 { #[cfg(feature = "wasi-p1")] return 1; }',
                        b'#[cfg(any())] fn f()->u64{return 0;}',
                        b'#[cfg(feature = "wasi-p1")]']:
            with self.subTest(content=content), self.assertRaises(FeatureError):
                render_module(content, resolve())


if __name__ == "__main__":
    unittest.main()

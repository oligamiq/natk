# Natk compiler build composition (A+B)

The compiler's build composition is distinct from an application's output
target or debug/release profile. The goal is to remove unneeded compiler
implementation and runtime-adapter emission machinery from the compiler Wasm.
An omitted output target is an explicit unsupported capability, never a
different target, relaxed validation, or a runtime failure after publication.

## First verified slice

- Default: `full`, Core and WASI p1/p2/p3. Existing source-bundle bytes remain unchanged; the full composition is raw passthrough.
- `browser`: Core-memoryless only; all three WASI lowering targets omitted.
  Core async, Flavor, safety proofs, ownership, and validation remain enabled.
  They are not represented as disabled features. Independent exclusion of
  these systems needs its own reachability and semantics audit.
- Explicit overrides: `--feature wasi-p3`, `--no-feature wasi-p2`, etc.;
  target order and dependency closure are deterministic. Core-memoryless is
  mandatory. WASI p1 requires adapter support; p2 and p3 require component
  adapter and adapter support. Contradictory or unknown flags reject.
- Native compiler admission and backend dispatch must independently reject
  omitted target requests with status 108 before output exists.

## Configuration syntax

The initial trusted bootstrap composition bridge supports bounded item cfg:

```rust
#[cfg(feature = "wasi-p1")]
use bootstrap::wasi_adapter_p1::p1_stdout_header;

#[cfg(not(feature = "wasi-p1"))]
fn supports_wasi_p1()->bool{return false;}
```

The annotated source is generated only for restricted builds, leaving the reviewed live source and existing full compiler tests untouched. Only annotated whole functions, imports, structs and enums are supported by
the bridge. It understands balanced delimiters, comments and quoted literals;
does not replace statements or erase arbitrary code using regex; unknown
feature predicates and nested/unsupported cfg are errors. Byte/line offsets
are preserved by replacing excluded spans with whitespace. Entire optional
modules can be omitted via explicit module names. Native cfg should later
use parser/item resolution under the same configuration rather than requiring
host preprocessing. This first bridge alone is not native cfg implementation.

## Source audit

`bootstrap/bundle_codegen.nk` is the sole adapter importer. Its p1 and
component emitters are distinct from the Core emitter; component p2/p3
runtime-fragment functions share a generated module but have separate
p2_/p3_ names. All adapter modules together occupy ~179 KB of source at
inspection time, which does not establish actual Wasm size reduction.
The initial overlay validates all relevant source SHA256 values against E3a (89ea1c0), identities and counts of adapter imports and functions, and the shape of the two component alternatives before constructing a specialized whole emitter for one selected component target. Every shared source edit must trigger re-audit of the overlay. P2/P3 native cfg can later move annotations to the generator itself. Target admission lives in prepare_bundle_initial and
compile_prepared_inner. Existing enabled-target byte verifier calls remain
on every supported emission path.

## Acceptance

- Executable compiler capability must be proven, not inferred from bundle size
  or a source manifest. Produce a verified full and restricted compiler Wasm
  from current source (no prebuilt-artifact substitution); compare emitted
  bytes and record precise feature configuration/build provenance.
- Full fixed-point stages 1/2/3 produce identical compiler bytes and all
  current positive/negative fixtures remain valid; full is default.
- Restricted compiler runs representative pure/IO Core programs and yields the
  same application bytes as full where supported. It rejects P1/P2/P3 requests
  with 108 and publishes no artifact; independently test p2/p3 opt-in and
  disabled sibling target. Existing typed/private safety behavior remains.
- Keep artifact/benchmark verification using existing shared target and approved
  existing repository worktree; no redundant worktree or heavy build cache.

## Stage-0 bridge invocation

```sh
python3 -B tools/bundle_compiler_features.py browser.nkb \
  --manifest browser.source.json --compiler-profile browser
python3 -B tools/bundle_compiler_features.py p3.nkb \
  --manifest p3.source.json --compiler-profile browser --feature wasi-p3
```

These commands produce compiler **source requests**, not compiler executables.
The existing verified full P2 compiler command must consume the bundle; the
produced compiler core Wasm can then be hosted by the existing explicit
memoryless backing. No existing checkout, compiler target, or build cache is
created by the composer. Feature statements are compiler-build-only; source
programs keep their existing independent `--target` and `--profile` options.

When concurrent compiler work is underway, pin the exact reviewed Git commit
without creating a worktree: supply `--source-revision
89ea1c0653f73d318ad58754727a9b6fd9ea19de`. The blob-based source bundle is
independent of concurrent uncommitted edits.

To compile a usable compiler executable and its deterministic build manifest in
one operation, use:

```sh
python3 -B tools/build_compiler_variant.py \
  --compiler-command /path/to/verified-full-command.wasm \
  --compiler-command-sha256 <verified-command-sha256> \
  --source-revision 89ea1c0653f73d318ad58754727a9b6fd9ea19de \
  --compiler-profile browser --feature wasi-p3 \
  --output native-p3.wasm --manifest native-p3.json
```

The output and manifest must be new files in the same existing directory.
The trusted command hash is checked before execution, and only its exact
copied bytes are executed. Strict Wasm validation passes before publication.
No runtime capability claim is inferred from that structural validation;
run the separate artifact acceptance test against the verified full artifact.

## Measured E3a stage-0 result (2027-01-02)

Source revision `89ea1c0653f73d318ad58754727a9b6fd9ea19de`; verified full
compiler-command SHA256:
`b0bf04e1c88efc73dd8113bcede605b08a3eff8627f4460e41bdc537700fedd0`.

| Composition | Compiler Wasm bytes | Reduction from full |
|---|---:|---:|
| default full | 777,982 | baseline |
| browser (Core only) | 687,760 | 11.60% |
| browser + wasi-p1 | 700,304 | 9.98% |
| browser + wasi-p2 | 726,218 | 6.65% |
| browser + wasi-p3 | 730,532 | 6.10% |

Artifact SHA256 values in the same order:

- `0de57be636cb286f45dea64c91271ceeb6988c1f9481749cce3b7e3e89eb5da0`
- `2e9a959f81fc1a0a523f866602a36f05fdddba20472039522d10f3fd23aa516f`
- `d7343b5b27e613983158f3884632af11503998efbcd1b6ed7943d3c8fa59ca16`
- `ffe920c2bddb9c113e309a8f99139afbf100ff039df9035dc54365b007df76c2`
- `0faf666191006846fc0df8725acf2ff61086c1255adb795588801dff8bfbc016`

The existing full compiler consumed actual composed source; default full
standalone build is byte-identical to the frozen E3a stage3 compiler.
Browser stage2 self-reproduction from the same source bundle is also
byte-identical. Every artifact passed strict Wasm and native memoryless ABI
validation. All five compilers produced the exact same pure Core and Core
I/O application bytes; pure Core executed to 42. Each enabled WASI target
compiled valid hello-world source in release and debug, generated bytes
identical to full, and executed in Wasmtime with exact stdout. Every omitted
WASI target returned status108 with no publication for both modes.
All five rejected type, cross-region access and required-optimization proof
violations without publication. The single-target compiler fixed points
were not run. General language-level cfg remains a follow-on.

Reproduce acceptance on actual artifacts:

```sh
python3 -B tools/test_compiler_features.py
python3 -B tools/test_build_compiler_variant.py
node tools/test_compiler_feature_artifacts.mjs full.wasm browser.wasm \
  --p1 p1.wasm --p2 p2.wasm --p3 p3.wasm
```

The independent source composition tests cover all eight combinations of
three WASI flags; one-target variants and full/browser have actual artifact
execution evidence. Build manifests bind the exact input source and output
artifact digests and record only structural validation by default.

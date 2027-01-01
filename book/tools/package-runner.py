#!/usr/bin/env python3
"""Attach the exact verified Playground engine and mark tested book blocks."""
import argparse
import hashlib
import html
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[2]
ENGINE = ('compile.mjs', 'compile-worker.mjs', 'run-worker.mjs', 'bundle.mjs',
          'host.mjs', 'wasm.mjs', 'runtime-diagnostics.mjs', 'compiler.wasm', 'compiler-proof.json')
# Exact example presets for existing hard optimization proofs. Never retry
# a failing callback as ordinary automatically. Other sources default callback.
REPORTING_PRESETS = {"sieve_annotated": "stack", "explicit_error": "ordinary", "negative-require": "ordinary"}
HEX = re.compile(r'[0-9a-f]{64}')
BLOCK = re.compile(r'<pre><code class="language-nk">(.*?)</code></pre>', re.S)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def examples():
    rows = {}
    sources = {}
    entries = []
    for filename, diagnostic in [("runnable.tsv", False), ("diagnostics.tsv", True)]:
        for line in (ROOT / "book/examples" / filename).read_text(encoding="utf-8").splitlines():
            if not line or line.startswith("#"):
                continue
            fields = line.split("\t")
            require(len(fields) in ((4, 6) if diagnostic else (3, 5)), "invalid interactive example row")
            if diagnostic:
                name, mode, expected, source, *module = fields
                require(mode in ("check", "runtime-diagnostic"), "invalid diagnostic mode")
            else:
                name, expected, source, *module = fields
                mode = "run"
            entries.append((name, mode, expected, source, module))
    for name, mode, expected, source, module in entries:
        require(re.fullmatch(r"[A-Za-z0-9_-]+", name) and name not in rows and
                (expected.isdecimal() if mode != "runtime-diagnostic" else expected in ("overflow", "bounds")), "invalid interactive id/result")
        p = ROOT / source
        require(p.resolve().is_relative_to(ROOT) and p.is_file() and not p.is_symlink(), "unsafe interactive source")
        body = p.read_text(encoding="utf-8")
        require(body.endswith("\n") and body not in sources, "ambiguous or unterminated interactive source")
        modules = []
        if module:
            path, module_source = module
            require(re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*", path), "invalid module path")
            mp = ROOT / module_source
            require(mp.resolve().is_relative_to(ROOT) and mp.is_file() and not mp.is_symlink(), "unsafe linked module source")
            text = mp.read_text(encoding="utf-8")
            modules.append({"path": path, "source": text, "sha256": sha(text.encode())})
        require(len(body.encode()) + sum(len(x["source"].encode()) for x in modules) < 60_000, "interactive source budget exceeded")
        rows[name] = {"mode": mode, "reporting": REPORTING_PRESETS.get(name, "callback"), "source_sha256": sha(body.encode()), "expected": expected, "modules": modules}
        sources[body] = name
    return rows, sources


def unavailable_sources():
    # Reasons are explicit, not inferred from whether a source has fn main.
    groups = {
        "ホスト機能・WASI・ファイル入出力が必要": [f"examples/codes/{name}.nk" for name in ("hello-world", "hello-file", "storage", "input-checksum", "publish-bytes", "async-pending", "async-pending-non-tail", "async-inline-proof")] + ["book/examples/select-demo.nk"],
        "ブラウザ実行は整数の返り値のみ": ["examples/codes/string.nk"],
        "モジュール定義のみ（単独では実行不可）": ["book/examples/module-math.nk"],
        "現在のブラウザコンパイラでは未対応の最適化検証": ["examples/codes/optimization.nk"],
    }
    result = {}
    for reason, paths in groups.items():
        for path in paths:
            p = ROOT / path
            if p.is_file():
                result[p.read_text(encoding="utf-8")] = reason
    return result


def package(book, dist, revision):
    require(re.fullmatch(r'[0-9a-f]{40}', revision), 'expected full revision')
    require((book / 'index.html').is_file() and not (book / 'natk-runner').exists(), 'book missing or runner already packaged')
    manifest = json.loads((dist / 'manifest.json').read_text())
    asset_bytes = {}
    for name in ENGINE:
        path = dist / name
        require(path.is_file() and not path.is_symlink() and path.stat().st_size <= 2_000_000, 'invalid engine file: ' + name)
        data = path.read_bytes()
        require(HEX.fullmatch(manifest.get(name, '')) and sha(data) == manifest[name], 'engine manifest mismatch: ' + name)
        asset_bytes[name] = data
    proof = json.loads(asset_bytes['compiler-proof.json'])
    require(proof.get('revision') == revision and proof.get('fixed_point_stages') == [1, 2, 3]
            and proof.get('size') == len(asset_bytes['compiler.wasm']) and proof.get('sha256') == sha(asset_bytes['compiler.wasm'])
            and HEX.fullmatch(proof.get('source_bundle_sha256','')), 'compiler fixed-point identity mismatch')
    require(asset_bytes['compiler.wasm'].startswith(b'\0asm\x01\0\0\0'), 'invalid Core compiler header')
    compile_src = asset_bytes['compile.mjs'].decode()
    require(compile_src.count('export const WEB_REPORTING_SUPPORTED=true;') == 1, 'verified Web reporting capability pin missing')
    for var, literal in [('COMPILER_REVISION', repr(revision)), ('COMPILER_SHA256', repr(proof['sha256'])), ('COMPILER_SIZE', str(proof['size']))]:
        require(compile_src.count(f'export const {var}={literal};') == 1, 'generated compiler pin mismatch: '+var)
    rows, sources = examples()
    unsupported = unavailable_sources()
    seen = set()
    replacements = []
    for page in sorted(book.rglob('*.html')):
        content = page.read_text(encoding='utf-8')
        def annotate(match):
            body = html.unescape(match.group(1))
            name = sources.get(body)
            if name is None:
                reason = unsupported.get(body, "説明用の断片、またはブラウザ実行未検証（CLIを参照）")
                return match.group(0).replace('class="language-nk"', f'class="language-nk" data-natk-unavailable="{html.escape(reason, quote=True)}"', 1)
            seen.add(name)
            return match.group(0).replace('class="language-nk"', f'class="language-nk" data-natk-run="{name}" data-natk-revision="{revision}" data-natk-sha256="{rows[name]["source_sha256"]}" data-natk-mode="{rows[name]["mode"]}" data-natk-reporting="{rows[name]["reporting"]}"', 1)
        result = BLOCK.sub(annotate, content)
        if result != content:
            replacements.append((page, result))
    require(seen == set(rows), 'allowlisted source not present as exact complete block: '+str(sorted(set(rows)-seen)))
    runner = book / 'natk-runner' / revision
    runner.mkdir(parents=True)
    for name, data in asset_bytes.items():
        (runner / name).write_bytes(data)
    # Browser obtains only metadata and verified compiler bytes on explicit run.
    # Expected values remain test metadata; actual output comes from the worker.
    packaged = {'revision': revision, 'web_reporting': True, 'compiler': {'size': proof['size'], 'sha256': proof['sha256']},
                'examples': rows, 'assets_sha256': {name: sha(data) for name, data in asset_bytes.items()}}
    (runner / 'examples.json').write_text(json.dumps(packaged, ensure_ascii=False, indent=2, sort_keys=True)+'\n', encoding='utf-8')
    for page, content in replacements:
        page.write_text(content, encoding='utf-8')
    print(f'Packaged {len(rows)} exact interactive examples and {len(asset_bytes)} engine files from compiler {revision}')


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('book', type=Path)
    p.add_argument('playground_dist', type=Path)
    p.add_argument('revision')
    a = p.parse_args()
    try:
        package(a.book, a.playground_dist, a.revision)
    except (OSError, ValueError, TypeError) as exc:
        p.exit(1, f'book runner packaging failed: {exc}\n')


if __name__ == '__main__':
    main()

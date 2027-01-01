#!/usr/bin/env python3
"""Exercise the built tutorial in Chrome, including visible theme colors.

Usage: python3 book/tools/check-highlighting.py PATH_TO_BUILT_BOOK
CHROME can select a different compatible Chromium executable.
"""
import html
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

SOURCE = """// fn not a keyword
/* @id<'a> */
#[require(no_alloc)]
fn calc<'a>(x: Counter @ id<'a>, first: bool) -> u64 {
    let n: u64 = 0xff + 0b10 + 0o7 + 1_000 + 2.5e+3;
    let 日本fn: u64 = 2;
    let flag = true;
    let exists: u64 = 0;
    let s: str16 = "a \\"quote\\" <tag> fx";
    return n;
}
struct exists<'a> { size: u64 }
fn same<'a>(x: exists<'a>) -> exists<'a> { return x; }
trait Fixture { type Item; }
impl Fixture for Counter { type Item = u64; }
fn type(x: u64) -> u64 { return x; }
"""

PROBE = r"""
<script>
document.addEventListener("DOMContentLoaded", function () {
    const nk = [...document.querySelectorAll('pre code.language-nk')];
    const shell = document.querySelector('pre code.language-sh');
    const fixture = document.querySelector('#highlight-fixture');
    function collect(block) {
        return block ? {
            text: block.textContent,
            tokens: [...block.querySelectorAll('span[class^="hljs-"]')]
                .map(node => [node.className, node.textContent])
        } : null;
    }
    function colors(block) {
        if (!block) return {};
        return Object.fromEntries(
            ['keyword', 'type', 'number', 'string', 'operator', 'meta', 'comment', 'symbol', 'literal']
                .map(kind => {
                    const node = block.querySelector('.hljs-' + kind);
                    return [kind, node ? getComputedStyle(node).color : null];
                })
        );
    }
    document.querySelector('#mdbook-theme-light').click();
    const light = { ink: fixture && getComputedStyle(fixture).color, ...colors(fixture) };
    document.querySelector('#mdbook-theme-navy').click();
    const dark = { ink: fixture && getComputedStyle(fixture).color, ...colors(fixture) };
    const result = document.createElement('script');
    result.id = 'highlight-test-result';
    result.type = 'application/json';
    result.textContent = JSON.stringify({
        blocks: nk.filter(block => block !== fixture).map(collect),
        fixture: collect(fixture),
        shell: collect(shell),
        plain: collect(document.querySelector('#plain-fixture')),
        light, dark
    });
    document.body.append(result);
});
</script>
"""

MARKER = re.compile(r'<script id="highlight-test-result" type="application/json">(.*?)</script>', re.S)


def fetch_probe(chrome, page, profile):
    rendered = subprocess.run(
        [chrome, "--headless", "--disable-gpu", "--no-first-run",
         "--no-default-browser-check", "--disable-dev-shm-usage",
         "--user-data-dir=" + str(profile), "--virtual-time-budget=1000",
         "--dump-dom", page.as_uri()],
        check=True, capture_output=True, text=True, timeout=45,
    ).stdout
    match = MARKER.search(rendered)
    assert match, f"No browser test data: {page.name}"
    return json.loads(match.group(1))


def token(block, kind, text):
    return ["hljs-" + kind, text] in block["tokens"]


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    book = Path(sys.argv[1]).resolve()
    chrome = os.environ.get("CHROME") or shutil.which("google-chrome") or shutil.which("chromium")
    if not chrome:
        raise SystemExit("Chrome/Chromium required for browser verification")
    with tempfile.TemporaryDirectory(prefix="natk-book-highlight-") as temp:
        temp = Path(temp)
        # Preserve the caller's build: augment only a disposable copy.
        replica = temp / "book"
        shutil.copytree(book, replica)
        fixtures = (
            '<pre><code id="highlight-fixture" class="language-nk">'
            + html.escape(SOURCE) + '</code></pre>'
            + '<pre><code id="plain-fixture" class="language-text">fn plain() -&gt; u64</code></pre>'
        )
        results = {}
        for filename in ("getting-started.html", "regions.html"):
            page = replica / filename
            content = page.read_text(encoding="utf-8")
            if filename == "getting-started.html":
                assert "</main>" in content
                content = content.replace("</main>", fixtures + "</main>", 1)
            assert "</body>" in content
            page.write_text(content.replace("</body>", PROBE + "</body>", 1), encoding="utf-8")
            results[filename] = fetch_probe(chrome, page, temp / "profile")
        started = results["getting-started.html"]
        example = next(block for block in started["blocks"] if block["text"].startswith("fn main()"))
        assert token(example, "keyword", "fn"), "actual tutorial Natk block lacks keyword highlighting"
        assert token(example, "type", "u64") and token(example, "number", "42")
        assert example["text"] == "fn main() -> u64 {\n    return 42;\n}\n"
        region = next(block for block in results["regions.html"]["blocks"] if "fn choose<'a>" in block["text"])
        assert token(region, "keyword", "fn") and token(region, "meta", "@ id")
        assert token(region, "symbol", "'a")
        existential = next(block for block in results["regions.html"]["blocks"] if "fn new_arena() -> exists" in block["text"])
        assert token(existential, "keyword", "exists"), "explicit result binder not highlighted"
        assert token(existential, "symbol", "'r") and token(existential, "keyword", "fn")
        assert started["shell"]["tokens"], "existing shell highlighting lost"
        assert started["plain"]["tokens"] == [], "plain text unexpectedly highlighted"
        fixture = started["fixture"]
        assert fixture["text"] == SOURCE, "highlighting changed literal source"
        assert fixture["tokens"].count(["hljs-keyword", "fn"]) == 3, "identifier or comment colored as keyword"
        assert not token(fixture, "keyword", "exists"), "ordinary identifier or nominal type incorrectly reserved"
        assert fixture["tokens"].count(["hljs-keyword", "type"]) == 2, "contextual associated type not highlighted or ordinary identifier incorrectly reserved"
        expected = (
            ("comment", "// fn not a keyword"),
            ("comment", "/* @id<'a> */"),
            ("meta", "#[require(no_alloc)]"),
            ("keyword", "return"),
            ("literal", "true"),
            ("type", "bool"),
            ("type", "str16"),
            ("symbol", "'a"),
            ("meta", "@ id"),
            ("operator", "->"),
            ("operator", "+"),
            ("number", "0xff"),
            ("number", "0b10"),
            ("number", "0o7"),
            ("number", "1_000"),
            ("number", "2.5e+3"),
            ("string", '"a \\"quote\\" <tag> fx"'),
        )
        for kind, spelling in expected:
            assert token(fixture, kind, spelling), f"missing {kind}: {spelling}"
        for theme in ("light", "dark"):
            colors = started[theme]
            for kind, value in colors.items():
                if kind != "ink":
                    assert value and value != colors["ink"], f"{theme} theme: {kind} has no visible color"
            print(theme, json.dumps(colors))
    print("PASS tutorial Natk highlighting: actual examples, lexical classes, unchanged plain and shell, light/navy colors.")


if __name__ == "__main__":
    main()

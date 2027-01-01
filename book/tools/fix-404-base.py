#!/usr/bin/env python3
"""Use a self-contained 404 at both public mount points (no root asset requests)."""
from pathlib import Path
import sys

if len(sys.argv) != 2:
    raise SystemExit(f"Usage: {sys.argv[0]} BUILT_BOOK")
path = Path(sys.argv[1]) / "404.html"
source = path.read_text(encoding="utf-8")
if source.count('<base href="/">') != 1 or "Page not found - The Natk Tutorial Book" not in source:
    raise SystemExit("unexpected mdBook 404: refuse to rewrite")
# Updating mdBook's <base> with JS still permits speculative preload requests
# to the owner site's root. Use a standalone error page with no remote assets.
path.write_text('''<!DOCTYPE html>
<html lang="ja">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Page not found - The Natk Tutorial Book</title>
<link rel="icon" href="data:,">
<style>
:root { color-scheme: light dark; font-family: system-ui, sans-serif; }
body { margin: 3rem auto; padding: 0 1.5rem; max-width: 42rem; line-height: 1.65; }
</style>
</head>
<body>
<main>
<h1>404: ページが見つかりません</h1>
<p>The Natk Tutorial Book のページが見つかりませんでした。</p>
<p><a id="book-home" href="https://natk-book.pages.dev/">教程の最初に戻る</a></p>
<noscript><p><a href="https://oligamiq.github.io/natk/">GitHub Pages 版</a></p></noscript>
</main>
<script>
const local = location.hostname === "127.0.0.1" || location.hostname === "localhost";
const project = location.hostname === "oligamiq.github.io" ||
                (local && location.pathname.startsWith("/natk/"));
if (project || local || location.hostname === "natk-book.pages.dev") {
    document.getElementById("book-home").href = project ? "/natk/" : "/";
}
</script>
</body>
</html>
''', encoding="utf-8")

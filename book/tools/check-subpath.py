#!/usr/bin/env python3
"""Test the same book on HTTP / and /natk/ with real Chrome and relative assets."""
from functools import partial
from html.parser import HTMLParser
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
from urllib.parse import urljoin, urlsplit
from urllib.request import urlopen


class PageLinks(HTMLParser):
    def __init__(self):
        super().__init__()
        self.links = []

    def handle_starttag(self, tag, attrs):
        if tag in ("a", "link", "script", "img", "iframe"):
            self.links.extend(value for key, value in attrs
                              if key in ("href", "src") and value)


def browser(chrome, url, profile):
    return subprocess.run(
        [chrome, "--headless", "--disable-gpu", "--no-first-run",
         "--no-default-browser-check", "--disable-dev-shm-usage",
         "--user-data-dir=" + str(profile), "--virtual-time-budget=4000",
         "--dump-dom", url], check=True, capture_output=True, text=True,
        timeout=45,
    ).stdout


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    book = Path(sys.argv[1]).resolve()
    chrome = os.environ.get("CHROME") or shutil.which("google-chrome") or shutil.which("chromium")
    if not chrome:
        raise SystemExit("Chrome/Chromium required for browser verification")
    pages = sorted(book.rglob("*.html"))
    assert pages and (book / "404.html").is_file()
    with tempfile.TemporaryDirectory(prefix="natk-book-subpath-") as temp_name:
        temp = Path(temp_name)
        seen = []

        class Handler(SimpleHTTPRequestHandler):
            def translate_path(self, path):
                path = urlsplit(path).path
                if path.startswith("/natk/"):
                    path = path[len("/natk"):]
                # Simulate the Pages custom 404 for a deeply missing URL.
                if path == "/missing/deep/page":
                    path = "/404.html"
                return super().translate_path(path)

            def send_response(self, code, message=None):
                if code == 200 and urlsplit(self.path).path in ("/missing/deep/page", "/natk/missing/deep/page"):
                    code = 404
                super().send_response(code, message)

            def log_request(self, code="-", size="-"):
                seen.append((urlsplit(self.path).path, int(code)))

            def log_message(self, *args):
                pass

        server = ThreadingHTTPServer(("127.0.0.1", 0), partial(Handler, directory=str(book)))
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            origin = f"http://127.0.0.1:{server.server_port}"
            for prefix in ("/", "/natk/"):
                root = origin + prefix
                mount = "project" if prefix == "/natk/" else "root"
                checked = set()
                for page in pages:
                    # Standalone 404 return link is tested via Chrome below.
                    base = root if page.name == "404.html" else root + page.relative_to(book).as_posix()
                    links = PageLinks()
                    links.feed(page.read_text(encoding="utf-8"))
                    for link in links.links:
                        parsed = urlsplit(link)
                        if parsed.scheme or parsed.netloc or link.startswith("#"):
                            continue
                        absolute = urlsplit(urljoin(base, link))
                        assert absolute.path.startswith(prefix), f"link escaped mount: {page.name}: {link}"
                        url = absolute._replace(fragment="").geturl()
                        if url not in checked:
                            with urlopen(url, timeout=10) as result:
                                assert result.status == 200, url
                            checked.add(url)
                # A chapter exercises relative resources and real syntax spans,
                # not just the existence of the JavaScript files.
                seen.clear()
                region = browser(chrome, root + "regions.html", temp / (mount + "-region"))
                assert re.search(r'<span class="hljs-keyword">fn</span>', region), "chapter lost syntax highlighting"
                assert any(path.startswith(prefix + "theme/natk-highlight-") and code == 200 for path, code in seen), "highlight resource not loaded"
                # mdBook automatically runs search from a query-string request.
                seen.clear()
                searched = browser(chrome, root + "?search=Counter", temp / (mount + "-search"))
                header = re.search(r'id="mdbook-searchresults-header"[^>]*>([^<]+)</div>', searched)
                assert header and re.search(r'[1-9][0-9]* search results?', header.group(1)), "search did not return actual results"
                results = re.search(r'<ul id="mdbook-searchresults"[^>]*>(.*?)</ul>', searched, re.S)
                assert results and 'href="' in results.group(1), "search links missing"
                links = PageLinks()
                links.feed(results.group(1))
                assert links.links and all(urlsplit(urljoin(root, x)).path.startswith(prefix) for x in links.links), "search escaped mount"
                assert any(path.startswith(prefix + "searchindex-") and code == 200 for path, code in seen), "search index not loaded under mount"
                # A missing nested URL must link to the mounted book without
                # requesting any unrelated owner-root assets.
                seen.clear()
                missing = browser(chrome, root + "missing/deep/page", temp / (mount + "-missing"))
                assert "Page not found - The Natk Tutorial Book" in missing
                assert (prefix + "missing/deep/page", 404) in seen, "custom 404 status not simulated"
                assert re.search(r'id="book-home"[^>]*href="' + re.escape(prefix) + r'"', missing), "404 return link not mounted"
                assert all(path == prefix + "missing/deep/page" for path, _ in seen), f"404 requested unrelated assets: {seen}"
                print(f"PASS HTTP mount {prefix}: {len(checked)} distinct local links, live syntax highlight, search results and 404 return link")
        finally:
            server.shutdown()
            server.server_close()
            thread.join()


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Local-only static HTTP server. No compile API or user source upload."""
import argparse
import functools
import http.server
from pathlib import Path
CSP="default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; worker-src 'self'; connect-src 'self' blob:; img-src 'self' data:; base-uri 'none'; object-src 'none'; form-action 'none'; frame-ancestors 'none'"
WORKER_CSP="default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'none'; worker-src 'none'; object-src 'none'; base-uri 'none'"
class StaticHandler(http.server.SimpleHTTPRequestHandler):
    extensions_map={**http.server.SimpleHTTPRequestHandler.extensions_map,".mjs":"text/javascript",".wasm":"application/wasm"}
    def end_headers(self):
        self.send_header("Content-Security-Policy",WORKER_CSP if self.path.split("?")[0].endswith(("-worker.mjs","-worker.js")) else CSP)
        self.send_header("X-Content-Type-Options","nosniff")
        self.send_header("Referrer-Policy","no-referrer")
        self.send_header("Cache-Control","no-store")
        super().end_headers()
    def list_directory(self,path):
        self.send_error(404)
        return None
def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--root",type=Path,default=Path(__file__).resolve().parent)
    p.add_argument("--port",type=int,default=8765)
    a=p.parse_args()
    root=a.root.resolve(strict=True)
    if not (root/"compiler.wasm").is_file() or not (root/"index.html").is_file():
        p.error("root must be packaged playground directory")
    server=http.server.ThreadingHTTPServer(("127.0.0.1",a.port),functools.partial(StaticHandler,directory=str(root)))
    print(f"PORT={server.server_port}\nhttp://127.0.0.1:{server.server_port}/",flush=True)
    try: server.serve_forever()
    except KeyboardInterrupt: pass
    finally: server.server_close()
if __name__=="__main__":main()

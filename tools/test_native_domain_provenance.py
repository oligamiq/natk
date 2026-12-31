"""Exercise actual Native known-domain source provenance, no new ABI."""
from __future__ import annotations
import argparse
import subprocess
from pathlib import Path
from test_native_typed_admission import BASE, ROOT, actual, bundle

SOURCE=(ROOT/"natk-core/tests/fixtures/native-domain-provenance.nk").read_text()
INIT_CROSS=(ROOT/"natk-core/tests/fixtures/native-domain-cross-init.nk").read_text()
CLOSING_CROSS=(ROOT/"natk-core/tests/fixtures/native-domain-cross-closing.nk").read_text()

def examples() -> list[tuple[str,str]]:
    s=SOURCE
    unknown=s.replace("let left=left1;","let left=pass(left1);")
    unknown_both=unknown.replace("let right=right1;","let right=pass(right1);")
    unknown_cross=unknown_both.replace("release_outstate<Counter>(left,lempty)",
                                      "release_outstate<Counter>(left,rempty)").replace(
                                      "release_outstate<Counter>(right,rempty)",
                                      "release_outstate<Counter>(right,lempty)")
    closing=CLOSING_CROSS.replace("let wrong=release_empty<Counter>(recovered,s);","let wrong=release_empty<Counter>(left1,s);").replace(
          "finish(left1)+finish(wrong)+42","finish(recovered)+finish(wrong)+42")
    return [("known",s),("unknown-helper",unknown),("unknown-cross-host-rejects",unknown_cross),("closing",closing)]

def negatives() -> list[tuple[str,str,int]]:
    s=SOURCE
    cross=s.replace("release_outstate<Counter>(left,lempty)",
                    "release_outstate<Counter>(left,rempty)").replace(
                    "release_outstate<Counter>(right,rempty)",
                    "release_outstate<Counter>(right,lempty)")
    old=s.replace("release_outstate<Counter>(left,lempty)","release_outstate<Counter>(left1,lempty)")
    return [("crossed-live",cross,217),("crossed-init",INIT_CROSS,217),("crossed-closing",CLOSING_CROSS,217),("moved-domain",old,218)]

def main() -> None:
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("command",type=Path)
    p.add_argument("output",type=Path)
    args=p.parse_args()
    for profile,marker in [("release","@typed-copy"),("debug","@typed-copy-dbg")]:
        for name,src in examples():
            r=actual(args.command,bundle(marker,src.encode(),[BASE]))
            assert r.returncode==0 and r.stdout,(name,profile,r)
            out=args.output/f"{name}-{profile}.wasm"
            with out.open("xb") as f:f.write(r.stdout)
            subprocess.run(["wasm-tools","validate","--features=wasm1,multi-value",str(out)],check=True)
            print(f"{name} {profile}: {out.stat().st_size} B")
        for name,src,expected in negatives():
            payload=bundle(marker,src.encode(),[BASE])
            r=actual(args.command,payload)
            packed=int(r.stderr.strip());status=packed&1023
            a,b=(packed>>10)&134217727,(packed>>37)&134217727
            rejected=payload[a:b]
            exact={"crossed-live":b"left,rempty","crossed-init":b"right,s",
                   "crossed-closing":b"recovered,s","moved-domain":b"left1"}[name]
            assert r.returncode!=0 and not r.stdout and status==expected and rejected==exact,(name,profile,status,rejected)
            print(f"{name} {profile}: status={status} span={rejected!r} published=0")
    print("NATIVE_DOMAIN_PROVENANCE_GREEN")

if __name__=="__main__":main()
